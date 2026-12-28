#include "bridge.h"
#include "with-bridge/src/main.rs.h"

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_Sequence.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <STEPCAFControl_Writer.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <StepData_StepModel.hxx>
#include <StepRepr_NextAssemblyUsageOccurrence.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TDataStd_Name.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <cmath>
#include <sstream>
#include <stdexcept>
#include <unordered_set>

namespace frc {

/// Turns every OCCT exception into one that cxx reports as `Err`
template <class F>
static auto guard(F&& f) -> decltype(f())
{
    try {
        return f();
    } catch (const Standard_Failure& e) {
        const char* text = e.what();
        throw std::runtime_error(std::string("OCCT: ") + (text ? text : "no text"));
    }
}

static uint64_t id(const TopoDS_Shape& s) { return reinterpret_cast<uint64_t>(s.TShape().get()); }
static gp_Pnt point(std::array<double, 3> p) { return gp_Pnt(p[0], p[1], p[2]); }
static std::array<double, 3> array(const gp_Pnt& p) { return {p.X(), p.Y(), p.Z()}; }

static std::unique_ptr<Shape> make(const TopoDS_Shape& s)
{
    auto out = std::make_unique<Shape>();
    out->shape = s;
    return out;
}

std::unique_ptr<Shape> cuboid(std::array<double, 3> size, std::array<double, 3> at)
{
    return guard([&] { return make(BRepPrimAPI_MakeBox(point(at), size[0], size[1], size[2]).Solid()); });
}

std::unique_ptr<Shape> build_box(std::array<double, 3> size, std::array<double, 3> at)
{
    return guard([&] {
        for (double v : size)
            if (!std::isfinite(v) || v <= Precision::Confusion()) throw std::runtime_error("the size of the box is not valid");
        for (double v : at)
            if (!std::isfinite(v)) throw std::runtime_error("the position of the box is not valid");
        const TopoDS_Shape solid = BRepPrimAPI_MakeBox(point(at), size[0], size[1], size[2]).Solid();
        if (!BRepCheck_Analyzer(solid).IsValid()) throw std::runtime_error("the result is not a valid solid");
        return make(solid);
    });
}

std::unique_ptr<Shape> cylinder(double r, double h, std::array<double, 3> at)
{
    return guard([&] { return make(BRepPrimAPI_MakeCylinder(gp_Ax2(point(at), gp::DZ()), r, h).Solid()); });
}

static bool removed(BRepBuilderAPI_MakeShape& maker, const TopoDS_Shape& s) { return maker.IsDeleted(s); }
static bool removed(const BRepTools_History& history, const TopoDS_Shape& s) { return history.IsRemoved(s); }

/// Result as one valid solid, with the history of all faces of the inputs
template <class History>
static std::unique_ptr<Shape> valid(const TopoDS_Shape& result, History& changes, std::initializer_list<const Shape*> inputs)
{
    std::vector<TopoDS_Shape> solids;
    for (TopExp_Explorer ex(result, TopAbs_SOLID); ex.More(); ex.Next()) solids.push_back(ex.Current());
    if (solids.size() != 1) throw std::runtime_error("the result has " + std::to_string(solids.size()) + " solids");
    if (!BRepCheck_Analyzer(solids[0]).IsValid()) throw std::runtime_error("the result is not a valid solid");
    auto out = make(solids[0]);
    for (const Shape* input : inputs) {
        for (TopExp_Explorer ex(input->shape, TopAbs_FACE); ex.More(); ex.Next()) {
            const TopoDS_Shape& face = ex.Current();
            const auto& changed = changes.Modified(face);
            for (const TopoDS_Shape& f : changed) out->history.emplace_back(id(f), id(face));
            if (changed.IsEmpty() && !removed(changes, face)) out->history.emplace_back(id(face), id(face));
        }
    }
    return out;
}

template <class Maker>
static std::unique_ptr<Shape> finish(Maker& maker, std::initializer_list<const Shape*> inputs)
{
    if (!maker.IsDone()) throw std::runtime_error("the operation did not finish");
    return valid(maker.Shape(), maker, inputs);
}

std::unique_ptr<Shape> boolean(uint8_t op, const Shape& a, const Shape& b)
{
    return guard([&]() -> std::unique_ptr<Shape> {
        if (op == 0) {
            BRepAlgoAPI_Cut m(a.shape, b.shape);
            return finish(m, {&a, &b});
        }
        if (op == 1) {
            BRepAlgoAPI_Fuse m(a.shape, b.shape);
            return finish(m, {&a, &b});
        }
        BRepAlgoAPI_Common m(a.shape, b.shape);
        return finish(m, {&a, &b});
    });
}

template <class Maker>
static std::unique_ptr<Shape> on_edges(const Shape& s, rust::Slice<const uint64_t> edges, double value)
{
    return guard([&] {
        Maker m(s.shape);
        std::unordered_set<uint64_t> wanted(edges.begin(), edges.end());
        for (TopExp_Explorer ex(s.shape, TopAbs_EDGE); ex.More(); ex.Next())
            if (wanted.erase(id(ex.Current()))) m.Add(value, TopoDS::Edge(ex.Current()));
        if (!wanted.empty()) throw std::runtime_error("an edge does not belong to the shape");
        m.Build();
        return finish(m, {&s});
    });
}

std::unique_ptr<Shape> fillet(const Shape& s, rust::Slice<const uint64_t> edges, double radius)
{
    return on_edges<BRepFilletAPI_MakeFillet>(s, edges, radius);
}

std::unique_ptr<Shape> chamfer(const Shape& s, rust::Slice<const uint64_t> edges, double distance)
{
    return on_edges<BRepFilletAPI_MakeChamfer>(s, edges, distance);
}

std::unique_ptr<Shape> mirror(const Shape& s, std::array<double, 3> at, std::array<double, 3> normal)
{
    return guard([&] {
        gp_Trsf t;
        t.SetMirror(gp_Ax2(point(at), gp_Dir(normal[0], normal[1], normal[2])));
        BRepBuilderAPI_Transform m(s.shape, t, true);
        return finish(m, {&s});
    });
}

std::unique_ptr<Shape> merge(const Shape& s)
{
    return guard([&] {
        ShapeUpgrade_UnifySameDomain m(s.shape);
        m.Build();
        return valid(m.Shape(), *m.History(), {&s});
    });
}

static GProp_GProps solid_properties(const TopoDS_Shape& s)
{
    GProp_GProps p;
    BRepGProp::VolumeProperties(s, p);
    return p;
}

double volume(const Shape& s) { return solid_properties(s.shape).Mass(); }

rust::Vec<EdgeInfo> edges(const Shape& s)
{
    rust::Vec<EdgeInfo> out;
    for (TopExp_Explorer f(s.shape, TopAbs_FACE); f.More(); f.Next()) {
        GProp_GProps face;
        BRepGProp::SurfaceProperties(f.Current(), face);
        for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
            const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
            GProp_GProps line;
            BRepGProp::LinearProperties(edge, line);
            TopoDS_Vertex a, b;
            TopExp::Vertices(edge, a, b);
            out.push_back({id(f.Current()), array(face.CentreOfMass()), id(edge), array(line.CentreOfMass()),
                           array(BRep_Tool::Pnt(a)), array(BRep_Tool::Pnt(b))});
        }
    }
    return out;
}

rust::Vec<uint64_t> history(const Shape& s)
{
    rust::Vec<uint64_t> out;
    for (auto [now, before] : s.history) {
        out.push_back(now);
        out.push_back(before);
    }
    return out;
}

MeshData mesh(const Shape& s, double linear, double angular)
{
    return guard([&] {
        BRepMesh_IncrementalMesh(s.shape, linear, false, angular);
        MeshData out;
        for (TopExp_Explorer ex(s.shape, TopAbs_FACE); ex.More(); ex.Next()) {
            const TopoDS_Face& face = TopoDS::Face(ex.Current());
            TopLoc_Location at;
            Handle(Poly_Triangulation) t = BRep_Tool::Triangulation(face, at);
            if (t.IsNull()) throw std::runtime_error("a face has no triangles");
            BRepLib_ToolTriangulatedShape::ComputeNormals(face, t);
            const bool reversed = face.Orientation() == TopAbs_REVERSED;
            const uint32_t base = out.positions.size() / 3;
            for (int i = 1; i <= t->NbNodes(); i++) {
                const gp_Pnt p = t->Node(i).Transformed(at);
                gp_Dir n = t->Normal(i).Transformed(at);
                if (reversed) n.Reverse();
                for (double v : {p.X(), p.Y(), p.Z()}) out.positions.push_back(float(v));
                for (double v : {n.X(), n.Y(), n.Z()}) out.normals.push_back(float(v));
            }
            for (int i = 1; i <= t->NbTriangles(); i++) {
                int a, b, c;
                t->Triangle(i).Get(a, b, c);
                if (reversed) std::swap(b, c);
                for (int v : {a, b, c}) out.indices.push_back(base + v - 1);
            }
        }
        return out;
    });
}

static size_t count(const TopoDS_Shape& s, TopAbs_ShapeEnum kind)
{
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> found;
    TopExp::MapShapes(s, kind, found);
    return found.Extent();
}

SolidInfo inspect(const Shape& s)
{
    return guard([&] {
        SolidInfo out;
        out.solid = s.shape.ShapeType() == TopAbs_SOLID;
        out.valid = BRepCheck_Analyzer(s.shape).IsValid();
        out.vertices = count(s.shape, TopAbs_VERTEX);
        out.edges = count(s.shape, TopAbs_EDGE);
        const GProp_GProps p = solid_properties(s.shape);
        out.volume = p.Mass();
        out.center = array(p.CentreOfMass());
        GProp_GProps surface;
        BRepGProp::SurfaceProperties(s.shape, surface);
        out.area = surface.Mass();
        Bnd_Box box;
        BRepBndLib::AddOptimal(s.shape, box, false, false); // the shape itself, without triangles and tolerances
        out.low = array(box.CornerMin());
        out.high = array(box.CornerMax());
        for (TopExp_Explorer ex(s.shape, TopAbs_FACE); ex.More(); ex.Next()) {
            const TopoDS_Face& face = TopoDS::Face(ex.Current());
            TopLoc_Location at;
            Handle(Poly_Triangulation) t = BRep_Tool::Triangulation(face, at);
            FaceInfo info{false, {0, 0, 0}, uint32_t(t.IsNull() ? 0 : t->NbTriangles())};
            const BRepAdaptor_Surface a(face);
            if (a.GetType() == GeomAbs_Plane) {
                const gp_Pln plane = a.Plane();
                gp_Dir n = plane.Position().Direction();
                if ((face.Orientation() == TopAbs_REVERSED) == plane.Position().Direct()) n.Reverse();
                info.plane = true;
                info.normal = {n.X(), n.Y(), n.Z()};
            }
            out.faces.push_back(info);
        }
        return out;
    });
}

// --- assemblies ---

static Handle(XCAFDoc_ShapeTool) tool(const Handle(TDocStd_Document)& d) { return XCAFDoc_DocumentTool::ShapeTool(d->Main()); }

static void set_name(const TDF_Label& label, rust::Str name)
{
    TDataStd_Name::Set(label, TCollection_ExtendedString(std::string(name).c_str(), true));
}

static std::string get_name(const TDF_Label& label)
{
    Handle(TDataStd_Name) name;
    if (!label.FindAttribute(TDataStd_Name::GetID(), name)) return "";
    std::string out(name->Get().LengthOfCString(), '\0');
    char* data = out.data();
    name->Get().ToUTF8CString(data);
    return out;
}

/// OCCT counts instances through the whole life of the process. New numbers make equal documents give equal files.
static void number_instances(const Handle(StepData_StepModel)& model)
{
    int n = 0;
    for (int i = 1; i <= model->NbEntities(); i++) {
        auto use = Handle(StepRepr_NextAssemblyUsageOccurrence)::DownCast(model->Value(i));
        if (!use.IsNull()) use->SetId(new TCollection_HAsciiString(++n));
    }
}

Document::Document() { XCAFApp_Application::GetApplication()->NewDocument("BinXCAF", doc); }
Document::~Document() { doc->Close(); }
std::unique_ptr<Document> document()
{
    // OCCT writes statistics to stdout, which carries the answers of the geometry process
    Message::DefaultMessenger()->ChangePrinters().Clear();
    return guard([] { return std::make_unique<Document>(); });
}

size_t Document::add_part(rust::Str name, const Shape& s)
{
    return guard([&] {
        products.push_back(tool(doc)->AddShape(s.shape, false));
        set_name(products.back(), name);
        return products.size() - 1;
    });
}

size_t Document::add_assembly(rust::Str name)
{
    return guard([&] {
        products.push_back(tool(doc)->NewShape());
        set_name(products.back(), name);
        return products.size() - 1;
    });
}

void Document::add_child(size_t parent, size_t child, rust::Str name, std::array<double, 3> at, double turn)
{
    guard([&] {
        gp_Trsf move, rotation;
        move.SetTranslation(gp_Vec(at[0], at[1], at[2]));
        rotation.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), turn);
        set_name(tool(doc)->AddComponent(products.at(parent), products.at(child), TopLoc_Location(move * rotation)), name);
    });
}

rust::Vec<uint8_t> Document::write_step()
{
    return guard([&] {
        tool(doc)->UpdateAssemblies();
        STEPCAFControl_Writer writer;
        writer.SetNameMode(true);
        if (!writer.Transfer(doc)) throw std::runtime_error("the document could not be translated to STEP");
        number_instances(writer.ChangeWriter().Model());
        std::ostringstream text;
        if (writer.WriteStream(text) != IFSelect_RetDone) throw std::runtime_error("STEP could not be written");
        const std::string s = text.str();
        rust::Vec<uint8_t> out;
        out.reserve(s.size());
        for (char c : s) out.push_back(uint8_t(c));
        return out;
    });
}

void Document::read_step(rust::Slice<const uint8_t> data)
{
    guard([&] {
        std::istringstream text(std::string(reinterpret_cast<const char*>(data.data()), data.size()));
        STEPCAFControl_Reader reader;
        reader.SetNameMode(true);
        if (reader.ReadStream("input", text) != IFSelect_RetDone) throw std::runtime_error("STEP could not be read");
        if (!reader.Transfer(doc)) throw std::runtime_error("the STEP file has no shapes");
    });
}

static void walk(const Handle(XCAFDoc_ShapeTool)& t, const TDF_Label& label, const TopLoc_Location& at, const std::string& path,
                 rust::Vec<LeafInfo>& out)
{
    NCollection_Sequence<TDF_Label> children;
    if (t->GetComponents(label, children)) {
        for (const TDF_Label& child : children) {
            TDF_Label product;
            t->GetReferredShape(child, product);
            walk(t, product, at * t->GetLocation(child), path + (path.empty() ? "" : "\x1f") + get_name(child), out);
        }
        return;
    }
    const TopoDS_Shape shape = t->GetShape(label);
    for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
        const GProp_GProps p = solid_properties(ex.Current());
        out.push_back({path, get_name(label), p.Mass(), array(p.CentreOfMass().Transformed(at)), id(ex.Current())});
    }
}

rust::Vec<LeafInfo> Document::leaves() const
{
    return guard([&] {
        rust::Vec<LeafInfo> out;
        NCollection_Sequence<TDF_Label> roots;
        tool(doc)->GetFreeShapes(roots);
        for (const TDF_Label& root : roots) walk(tool(doc), root, TopLoc_Location(), "", out);
        return out;
    });
}

} // namespace frc
