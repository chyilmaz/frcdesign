#include "bridge.h"
#include "frc-geometry-worker/src/kernel.rs.h"

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <BRepLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_BezierCurve.hxx>
#include <GProp_GProps.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_HLRToShape.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Sequence.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <IMeshTools_Parameters.hxx>
#include <Quantity_Color.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <STEPCAFControl_Writer.hxx>
#include <STEPControl_Reader.hxx>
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
#include <TopoDS_Compound.hxx>
#include <UnitsMethods_LengthUnit.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_ColorTool.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <XCAFPrs.hxx>
#include <XCAFPrs_Style.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <algorithm>
#include <cmath>
#include <sstream>
#include <stdexcept>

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

static gp_Pnt point(const Point& p) { return gp_Pnt(p[0], p[1], p[2]); }
static gp_Dir direction(const Point& p) { return gp_Dir(p[0], p[1], p[2]); }
template <class T>
static Point array(const T& p) { return {p.X(), p.Y(), p.Z()}; }

static gp_Trsf transform(const Matrix& m)
{
    gp_Trsf t;
    t.SetValues(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
    return t;
}

static std::unique_ptr<Shape> make(const TopoDS_Shape& s)
{
    if (s.IsNull()) throw std::runtime_error("the operation gave no shape");
    auto out = std::make_unique<Shape>();
    out->shape = s;
    return out;
}

static std::vector<TopoDS_Shape> parts(const TopoDS_Shape& s, TopAbs_ShapeEnum kind)
{
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> found;
    TopExp::MapShapes(s, kind, found);
    std::vector<TopoDS_Shape> out;
    for (int i = 1; i <= found.Extent(); i++) out.push_back(found(i));
    return out;
}

/// The solids of a result: one solid, or a compound of several
static std::unique_ptr<Shape> solids(const TopoDS_Shape& s)
{
    if (s.IsNull()) throw std::runtime_error("the operation gave no shape");
    const auto found = parts(s, TopAbs_SOLID);
    if (found.empty()) throw std::runtime_error("nothing is left of the solid");
    if (found.size() == 1) return make(found[0]);
    TopoDS_Compound all;
    BRep_Builder b;
    b.MakeCompound(all);
    for (const auto& x : found) b.Add(all, x);
    return make(all);
}

// --- shapes ---

static TopoDS_Edge edge(const Segment& s)
{
    if (s.kind == 0) return BRepBuilderAPI_MakeEdge(point(s.a), point(s.b)).Edge();
    if (s.kind == 1) return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(point(s.a), point(s.mid), point(s.b)).Value()).Edge();
    if (s.kind == 3) {
        NCollection_Array1<gp_Pnt> poles(1, 4);
        poles(1) = point(s.a), poles(2) = point(s.mid), poles(3) = point(s.mid2), poles(4) = point(s.b);
        return BRepBuilderAPI_MakeEdge(Handle(Geom_BezierCurve)(new Geom_BezierCurve(poles))).Edge();
    }
    return BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(point(s.a), direction(s.mid)), s.radius)).Edge();
}

/// The material is left of an outer line and right of a hole. The signed area decides: the search of OCCT for a far point
/// (`MakeFace` with `Inside`, `ShapeFix_Face`) is wrong for some thin L shapes.
static TopoDS_Wire turned(const gp_Pln& plane, TopoDS_Wire wire, bool outer)
{
    BRepBuilderAPI_MakeFace m(plane, wire, false);
    if (!m.IsDone()) throw std::runtime_error("an outline gives no face");
    GProp_GProps p;
    BRepGProp::SurfaceProperties(m.Face(), p);
    if ((p.Mass() > 0) != outer) wire.Reverse();
    return wire;
}

std::unique_ptr<Shape> faces(rust::Slice<const Segment> segments, Point origin, Point normal)
{
    return guard([&] {
        const gp_Pln plane(point(origin), direction(normal));
        TopoDS_Compound all;
        BRep_Builder builder;
        builder.MakeCompound(all);
        size_t i = 0;
        while (i < segments.size()) {
            const uint32_t face = segments[i].face;
            std::vector<TopoDS_Wire> wires;
            while (i < segments.size() && segments[i].face == face) {
                const uint32_t wire = segments[i].wire;
                NCollection_List<TopoDS_Shape> edges;
                for (; i < segments.size() && segments[i].face == face && segments[i].wire == wire; i++) edges.Append(edge(segments[i]));
                BRepBuilderAPI_MakeWire m;
                m.Add(edges);
                if (!m.IsDone() || !m.Wire().Closed()) throw std::runtime_error("an outline is not closed");
                wires.push_back(m.Wire());
            }
            BRepBuilderAPI_MakeFace m(plane, turned(plane, wires[0], true), false);
            if (!m.IsDone()) throw std::runtime_error("an outline gives no face");
            for (size_t w = 1; w < wires.size(); w++) m.Add(turned(plane, wires[w], false));
            builder.Add(all, m.Face());
        }
        return make(all);
    });
}

std::unique_ptr<Shape> extrude(const Shape& f, Point v)
{
    return guard([&] { return solids(BRepPrimAPI_MakePrism(f.shape, gp_Vec(v[0], v[1], v[2])).Shape()); });
}

std::unique_ptr<Shape> revolve(const Shape& f, Point origin, Point axis, double angle)
{
    return guard([&] {
        const gp_Ax1 a(point(origin), direction(axis));
        if (angle > 2 * M_PI - 1e-9) return solids(BRepPrimAPI_MakeRevol(f.shape, a).Shape());
        return solids(BRepPrimAPI_MakeRevol(f.shape, a, angle).Shape());
    });
}

std::unique_ptr<Shape> moved(const Shape& s, Matrix m)
{
    return guard([&] {
        auto out = make(s.shape.Moved(TopLoc_Location(transform(m))));
        out->colors = s.colors;
        return out;
    });
}

std::unique_ptr<Shape> mirrored(const Shape& s, Point at, Point normal)
{
    return guard([&] {
        gp_Trsf t;
        t.SetMirror(gp_Ax2(point(at), direction(normal)));
        return make(BRepBuilderAPI_Transform(s.shape, t, true).Shape());
    });
}

std::unique_ptr<Shape> group()
{
    TopoDS_Compound all;
    BRep_Builder().MakeCompound(all);
    return make(all);
}

void add(Shape& g, const Shape& s) { guard([&] { BRep_Builder().Add(g.shape, s.shape); }); }

void add_colored(Shape& g, const Shape& s, uint32_t color)
{
    add(g, s);
    g.colors.resize(g.colors.size() + parts(s.shape, TopAbs_FACE).size(), color);
}

template <class Operation>
static TopoDS_Shape run(const TopoDS_Shape& a, const TopoDS_Shape& tools)
{
    NCollection_List<TopoDS_Shape> first, second;
    for (const auto& s : parts(a, TopAbs_SOLID)) first.Append(s);
    for (const auto& s : parts(tools, TopAbs_SOLID)) second.Append(s);
    Operation m;
    m.SetArguments(first);
    m.SetTools(second);
    m.Build();
    if (!m.IsDone() || m.HasErrors()) throw std::runtime_error("the solids could not be combined");
    return m.Shape();
}

std::unique_ptr<Shape> boolean(uint8_t op, const Shape& a, const Shape& tools)
{
    return guard([&] {
        if (op == 0) return solids(run<BRepAlgoAPI_Cut>(a.shape, tools.shape));
        if (op == 2) return solids(run<BRepAlgoAPI_Common>(a.shape, tools.shape));
        ShapeUpgrade_UnifySameDomain m(run<BRepAlgoAPI_Fuse>(a.shape, tools.shape));
        m.Build();
        return solids(m.Shape());
    });
}

double shared_volume(const Shape& a, const Shape& b)
{
    return guard([&] {
        // Solids that only touch give an empty result
        GProp_GProps p;
        BRepGProp::VolumeProperties(run<BRepAlgoAPI_Common>(a.shape, b.shape), p);
        return std::abs(p.Mass());
    });
}

/// Edges with their neighbour faces, without seams and without degenerated edges
static std::vector<TopoDS_Edge> sharp_edges(const TopoDS_Shape& s)
{
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> map;
    TopExp::MapShapesAndAncestors(s, TopAbs_EDGE, TopAbs_FACE, map);
    std::vector<TopoDS_Edge> out;
    for (int i = 1; i <= map.Extent(); i++) {
        const TopoDS_Edge& e = TopoDS::Edge(map.FindKey(i));
        if (BRep_Tool::Degenerated(e) || map(i).Extent() < 2) continue;
        if (map(i).First().IsSame(map(i).Last())) continue;
        out.push_back(e);
    }
    return out;
}

static gp_Pnt middle(const BRepAdaptor_Curve& c) { return c.Value((c.FirstParameter() + c.LastParameter()) / 2); }

static std::vector<TopoDS_Edge> select(const TopoDS_Shape& s, uint8_t selector, rust::Slice<const double> points)
{
    const auto all = sharp_edges(s);
    if (selector == 0) return all;
    std::vector<TopoDS_Edge> out;
    if (selector == 1) {
        const gp_Dir wanted(points[0], points[1], points[2]);
        for (const auto& e : all) {
            const BRepAdaptor_Curve c(e);
            if (c.GetType() == GeomAbs_Line && c.Line().Direction().IsParallel(wanted, 1e-6)) out.push_back(e);
        }
        return out;
    }
    for (size_t i = 0; i + 2 < points.size(); i += 3) {
        const gp_Pnt p(points[i], points[i + 1], points[i + 2]);
        const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
        const TopoDS_Edge* best = nullptr;
        double nearest = 0;
        for (const auto& e : all) {
            const BRepExtrema_DistShapeShape d(vertex, e);
            if (!d.IsDone() || d.Value() > 1e-3) continue;
            const double m = middle(BRepAdaptor_Curve(e)).Distance(p);
            if (!best || m < nearest) best = &e, nearest = m;
        }
        if (!best) throw std::runtime_error("a chosen edge does not exist any more; choose the edges again");
        bool known = false;
        for (const auto& e : out) known = known || e.IsSame(*best);
        if (!known) out.push_back(*best);
    }
    return out;
}

template <class Maker>
static std::unique_ptr<Shape> on_edges(const TopoDS_Shape& s, const std::vector<TopoDS_Edge>& edges, double size)
{
    Maker m(s);
    for (const auto& e : edges) m.Add(size, e);
    m.Build();
    if (!m.IsDone()) throw std::runtime_error("the size does not fit these edges");
    return solids(m.Shape());
}

std::unique_ptr<Shape> blend(const Shape& s, bool chamfer, uint8_t selector, rust::Slice<const double> points, double size)
{
    return guard([&] {
        const auto edges = select(s.shape, selector, points);
        if (edges.empty()) throw std::runtime_error("no edge fits the selection");
        try {
            return chamfer ? on_edges<BRepFilletAPI_MakeChamfer>(s.shape, edges, size) : on_edges<BRepFilletAPI_MakeFillet>(s.shape, edges, size);
        } catch (const Standard_Failure&) {
            throw std::runtime_error("the size does not fit these edges");
        }
    });
}

std::array<double, 6> bounds(const Shape& s)
{
    Bnd_Box box;
    BRepBndLib::AddOptimal(s.shape, box, false, false); // the shape itself, without triangles and tolerances
    const gp_Pnt a = box.CornerMin(), b = box.CornerMax();
    return {a.X(), a.Y(), a.Z(), b.X(), b.Y(), b.Z()};
}

rust::String fault(const Shape& s)
{
    return guard([&]() -> rust::String {
        if (parts(s.shape, TopAbs_SOLID).empty()) return "the result has no solid";
        if (!BRepCheck_Analyzer(s.shape).IsValid()) return "the result is not a valid solid";
        return "";
    });
}

// --- mesh ---

static void push(rust::Vec<float>& out, const gp_XYZ& p)
{
    out.push_back(float(p.X()));
    out.push_back(float(p.Y()));
    out.push_back(float(p.Z()));
}

static FaceData describe(const TopoDS_Face& face)
{
    FaceData out{};
    const BRepAdaptor_Surface a(face);
    const bool reversed = face.Orientation() == TopAbs_REVERSED;
    GProp_GProps p;
    BRepGProp::SurfaceProperties(face, p);
    out.area = p.Mass();
    if (a.GetType() == GeomAbs_Plane) {
        const gp_Ax3 at = a.Plane().Position();
        gp_Dir n = at.Direction();
        if (reversed == at.Direct()) n.Reverse();
        out.kind = 1;
        out.origin = array(p.CentreOfMass());
        out.axis = array(n);
        out.x = array(at.XDirection());
    } else if (a.GetType() == GeomAbs_Cylinder) {
        const gp_Cylinder c = a.Cylinder();
        const gp_Ax3 at = c.Position();
        out.kind = 2;
        // Middle of the face on the axis
        const double v = (a.FirstVParameter() + a.LastVParameter()) / 2;
        out.origin = array(at.Location().Translated(gp_Vec(at.Direction()) * v));
        out.axis = array(at.Direction());
        out.x = array(at.XDirection());
        out.radius = c.Radius();
        out.inner = reversed == at.Direct();
    }
    return out;
}

static void triangulate(const TopoDS_Shape& s, double linear, double angular)
{
    IMeshTools_Parameters p;
    p.Deflection = linear;
    p.Angle = angular;
    p.InParallel = true;
    // The edges of an extruded curve already have its points. The control of the surface puts thousands more on the flank of
    // each gear tooth without a smaller error.
    p.ControlSurfaceDeflection = false;
    for (const auto& f : parts(s, TopAbs_FACE)) {
        const auto kind = BRepAdaptor_Surface(TopoDS::Face(f)).GetType();
        if (kind == GeomAbs_BSplineSurface || kind == GeomAbs_BezierSurface || kind == GeomAbs_SurfaceOfRevolution || kind == GeomAbs_OffsetSurface || kind == GeomAbs_OtherSurface) p.ControlSurfaceDeflection = true;
    }
    BRepMesh_IncrementalMesh(s, p);
}

SolidData mesh(const Shape& s, double linear, double angular, double shortest, bool loose)
{
    return guard([&] {
        if (linear > 0) triangulate(s.shape, linear, angular);
        SolidData out{};
        const auto all = parts(s.shape, TopAbs_FACE);
        const bool colored = s.colors.size() == all.size();
        size_t number = 0;
        for (const auto& part : all) {
            const size_t mine = number++;
            if (linear <= 0) {
                out.faces.push_back(describe(TopoDS::Face(part)));
                continue;
            }
            const TopoDS_Face& face = TopoDS::Face(part);
            TopLoc_Location at;
            Handle(Poly_Triangulation) t = BRep_Tool::Triangulation(face, at);
            if (t.IsNull() && loose) continue;
            if (t.IsNull()) throw std::runtime_error("a face has no triangles");
            BRepLib_ToolTriangulatedShape::ComputeNormals(face, t);
            const bool reversed = face.Orientation() == TopAbs_REVERSED;
            const uint32_t base = out.positions.size() / 3;
            for (int i = 1; i <= t->NbNodes(); i++) {
                gp_Dir n = t->Normal(i).Transformed(at);
                if (reversed) n.Reverse();
                push(out.positions, t->Node(i).Transformed(at).XYZ());
                push(out.normals, n.XYZ());
            }
            for (int i = 1; i <= t->NbTriangles(); i++) {
                int a, b, c;
                t->Triangle(i).Get(a, b, c);
                if (reversed) std::swap(b, c);
                for (int v : {a, b, c}) out.indices.push_back(base + v - 1);
            }
            FaceData info = describe(face);
            info.triangles = uint32_t(t->NbTriangles());
            info.color = colored ? s.colors[mine] : 0;
            out.faces.push_back(info);
        }
        for (const auto& e : linear > 0 ? sharp_edges(s.shape) : std::vector<TopoDS_Edge>()) {
            const BRepAdaptor_Curve c(e);
            EdgeData info{};
            info.middle = array(middle(c));
            const double a = c.FirstParameter(), b = c.LastParameter();
            if (shortest > 0 && c.GetType() != GeomAbs_Circle && GCPnts_AbscissaPoint::Length(c) < shortest) continue;
            if (shortest > 0 && c.GetType() == GeomAbs_Circle && c.Circle().Radius() * (b - a) < shortest) continue;
            info.start = array(c.Value(a));
            info.end = array(c.Value(b));
            int steps = 24;
            if (c.GetType() == GeomAbs_Line) {
                info.kind = 1;
                steps = 1;
            } else if (c.GetType() == GeomAbs_Circle) {
                info.kind = 2;
                info.center = array(c.Circle().Location());
                info.axis = array(c.Circle().Axis().Direction());
                info.radius = c.Circle().Radius();
                steps = std::max(2, int(std::ceil(std::abs(b - a) / 0.2)));
            }
            for (int i = 0; i <= steps; i++) push(out.lines, c.Value(a + (b - a) * i / steps).XYZ());
            info.points = steps + 1;
            out.edges.push_back(info);
        }
        GProp_GProps volume, surface;
        BRepGProp::VolumeProperties(s.shape, volume);
        BRepGProp::SurfaceProperties(s.shape, surface);
        out.volume = volume.Mass();
        out.center = array(volume.CentreOfMass());
        const gp_Mat m = volume.MatrixOfInertia(); // about the centre of mass
        out.inertia = {m(1, 1), m(2, 2), m(3, 3), m(1, 2), m(1, 3), m(2, 3)};
        out.area = surface.Mass();
        out.solids = parts(s.shape, TopAbs_SOLID).size();
        return out;
    });
}

ViewData view(const Shape& s, Point to, Point x)
{
    return guard([&] {
        Handle(HLRBRep_Algo) algo = new HLRBRep_Algo();
        algo->Add(s.shape);
        algo->Projector(HLRAlgo_Projector(gp_Ax2(gp_Pnt(0, 0, 0), direction(to), direction(x))));
        algo->Update();
        algo->Hide();
        HLRBRep_HLRToShape found(algo);
        ViewData out{};
        const auto put = [&](const TopoDS_Shape& edges, bool hidden) {
            if (edges.IsNull()) return;
            BRepLib::BuildCurves3d(edges);
            for (const auto& e : parts(edges, TopAbs_EDGE)) {
                const BRepAdaptor_Curve c(TopoDS::Edge(e));
                const double a = c.FirstParameter(), b = c.LastParameter();
                const int steps = c.GetType() == GeomAbs_Line ? 1 : 96;
                for (int i = 0; i <= steps; i++) {
                    const gp_Pnt p = c.Value(a + (b - a) * i / steps);
                    out.points.push_back(p.X());
                    out.points.push_back(p.Y());
                }
                out.counts.push_back(steps + 1);
                out.hidden.push_back(hidden);
            }
        };
        put(found.VCompound(), false);
        put(found.OutLineVCompound(), false);
        put(found.HCompound(), true);
        put(found.OutLineHCompound(), true);
        return out;
    });
}

// --- STEP ---

void quiet() { Message::DefaultMessenger()->ChangePrinters().Clear(); }

static Handle(XCAFDoc_ShapeTool) tool(const Handle(TDocStd_Document)& d) { return XCAFDoc_DocumentTool::ShapeTool(d->Main()); }

/// Colour of each face of `s`. A colour of a face wins over the one of its solid, and that one over an assembly.
static std::vector<uint32_t> colors_of(const TopoDS_Shape& s, const NCollection_IndexedDataMap<TopoDS_Shape, XCAFPrs_Style, TopTools_ShapeMapHasher>& styles)
{
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
    TopExp::MapShapes(s, TopAbs_FACE, all);
    std::vector<uint32_t> out(all.Extent(), 0);
    bool any = false;
    // From the large shapes to the small ones
    for (int kind = TopAbs_COMPOUND; kind <= TopAbs_FACE; kind++) {
        for (int i = 1; i <= styles.Extent(); i++) {
            const TopoDS_Shape& owner = styles.FindKey(i);
            const XCAFPrs_Style& style = styles(i);
            if (owner.ShapeType() != kind || !style.IsSetColorSurf()) continue;
            double r, g, b;
            style.GetColorSurf().Values(r, g, b, Quantity_TOC_sRGB);
            const auto byte = [](double v) { return uint32_t(std::lround(std::clamp(v, 0.0, 1.0) * 255)); };
            const uint32_t color = 1u << 24 | byte(r) << 16 | byte(g) << 8 | byte(b);
            for (TopExp_Explorer e(owner, TopAbs_FACE); e.More(); e.Next()) {
                const int at = all.FindIndex(e.Current());
                if (at > 0) out[at - 1] = color, any = true;
            }
        }
    }
    if (!any) out.clear();
    return out;
}

/// Some makers write their solids inside out
static void face_outwards(TopoDS_Shape& s)
{
    GProp_GProps volume;
    BRepGProp::VolumeProperties(s, volume);
    if (volume.Mass() < 0) s.Reverse();
}

std::unique_ptr<Shape> read_step(rust::Slice<const uint8_t> data, bool loose)
{
    return guard([&] {
        std::istringstream text(std::string(reinterpret_cast<const char*>(data.data()), data.size()));
        Document made;
        const Handle(TDocStd_Document) doc = made.doc;
        XCAFDoc_DocumentTool::SetLengthUnit(doc, 1.0, UnitsMethods_LengthUnit_Millimeter); // the units of the file are converted
        STEPCAFControl_Reader reader;
        reader.SetColorMode(true);
        reader.SetNameMode(false);
        reader.SetLayerMode(false);
        if (reader.ReadStream("input", text) != IFSelect_RetDone) throw std::runtime_error("the STEP file could not be read");
        if (!reader.Transfer(doc)) throw std::runtime_error("the STEP file has no shapes");
        NCollection_Sequence<TDF_Label> roots;
        tool(doc)->GetFreeShapes(roots);
        TopoDS_Compound all;
        BRep_Builder b;
        b.MakeCompound(all);
        NCollection_IndexedDataMap<TopoDS_Shape, XCAFPrs_Style, TopTools_ShapeMapHasher> styles;
        for (const auto& root : roots) {
            const TopoDS_Shape s = XCAFDoc_ShapeTool::GetShape(root);
            if (s.IsNull()) continue;
            b.Add(all, s);
            XCAFPrs::CollectStyleSettings(root, TopLoc_Location(), styles);
        }
        if (parts(all, TopAbs_FACE).empty()) throw std::runtime_error("the STEP file has no shapes");
        const bool solid = !parts(all, TopAbs_SOLID).empty();
        if (!solid && !loose) throw std::runtime_error("the STEP file has surfaces but no solid");
        auto out = solid ? solids(all) : make(all);
        out->colors = colors_of(out->shape, styles);
        face_outwards(out->shape);
        return out;
    });
}

rust::Vec<uint8_t> pack(const Shape& s)
{
    return guard([&] {
        std::ostringstream text;
        const uint32_t count = uint32_t(s.colors.size());
        text.write(reinterpret_cast<const char*>(&count), sizeof count);
        text.write(reinterpret_cast<const char*>(s.colors.data()), std::streamsize(count * sizeof(uint32_t)));
        BinTools::Write(s.shape, text, false, false, BinTools_FormatVersion_CURRENT);
        const std::string all = text.str();
        rust::Vec<uint8_t> out;
        out.reserve(all.size());
        for (char c : all) out.push_back(uint8_t(c));
        return out;
    });
}

std::unique_ptr<Shape> unpack(rust::Slice<const uint8_t> data)
{
    return guard([&] {
        std::istringstream text(std::string(reinterpret_cast<const char*>(data.data()), data.size()));
        uint32_t count = 0;
        text.read(reinterpret_cast<char*>(&count), sizeof count);
        if (!text || size_t(count) * sizeof count > data.size()) throw std::runtime_error("the stored shape is damaged");
        std::vector<uint32_t> colors(count);
        text.read(reinterpret_cast<char*>(colors.data()), std::streamsize(count * sizeof(uint32_t)));
        TopoDS_Shape shape;
        BinTools::Read(shape, text);
        auto out = make(shape);
        out->colors = std::move(colors);
        face_outwards(out->shape);
        return out;
    });
}

static void set_name(const TDF_Label& label, rust::Str name)
{
    TDataStd_Name::Set(label, TCollection_ExtendedString(std::string(name).c_str(), true));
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
    return guard([] { return std::make_unique<Document>(); });
}

size_t Document::add_part(rust::Str name, const Shape& s, std::array<double, 3> c)
{
    return guard([&] {
        // Two parts can have the same shape; the document would join them into one product
        TDF_Label known;
        const bool twice = tool(doc)->FindShape(s.shape, known);
        products.push_back(tool(doc)->AddShape(twice ? BRepBuilderAPI_Copy(s.shape, false, false).Shape() : s.shape, false));
        set_name(products.back(), name);
        const Quantity_Color color(c[0], c[1], c[2], Quantity_TOC_sRGB);
        XCAFDoc_DocumentTool::ColorTool(doc->Main())->SetColor(products.back(), color, XCAFDoc_ColorSurf);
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

void Document::add_child(size_t parent, size_t child, rust::Str name, Matrix m)
{
    guard([&] { set_name(tool(doc)->AddComponent(products.at(parent), products.at(child), TopLoc_Location(transform(m))), name); });
}

rust::Vec<uint8_t> Document::write_step()
{
    return guard([&] {
        tool(doc)->UpdateAssemblies();
        STEPCAFControl_Writer writer;
        writer.SetNameMode(true);
        writer.SetColorMode(true);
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

std::unique_ptr<Document> open_step(rust::Slice<const uint8_t> data)
{
    return guard([&] {
        std::istringstream text(std::string(reinterpret_cast<const char*>(data.data()), data.size()));
        auto out = std::make_unique<Document>();
        XCAFDoc_DocumentTool::SetLengthUnit(out->doc, 1.0, UnitsMethods_LengthUnit_Millimeter);
        STEPCAFControl_Reader reader;
        reader.SetColorMode(true);
        reader.SetNameMode(true);
        reader.SetLayerMode(false);
        if (reader.ReadStream("input", text) != IFSelect_RetDone) throw std::runtime_error("the STEP file could not be read");
        if (!reader.Transfer(out->doc)) throw std::runtime_error("the STEP file has no shapes");
        return out;
    });
}

static rust::String name_of(const TDF_Label& label)
{
    Handle(TDataStd_Name) name;
    if (!label.FindAttribute(TDataStd_Name::GetID(), name)) return "";
    const TCollection_ExtendedString& text = name->Get();
    std::string out(size_t(text.LengthOfCString()) + 1, '\0');
    char* at = out.data();
    text.ToUTF8CString(at);
    return rust::String::lossy(out.c_str());
}

static uint32_t color_of(const Handle(XCAFDoc_ColorTool)& tool, const TDF_Label& label)
{
    Quantity_Color color;
    for (auto kind : {XCAFDoc_ColorSurf, XCAFDoc_ColorGen}) {
        if (!tool->GetColor(label, kind, color)) continue;
        double r, g, b;
        color.Values(r, g, b, Quantity_TOC_sRGB);
        const auto byte = [](double v) { return uint32_t(std::lround(std::clamp(v, 0.0, 1.0) * 255)); };
        return 1u << 24 | byte(r) << 16 | byte(g) << 8 | byte(b);
    }
    return 0;
}

Tree Document::tree()
{
    return guard([&] {
        Tree out;
        const auto colors = XCAFDoc_DocumentTool::ColorTool(doc->Main());
        products.clear();
        const auto place = [&](const TDF_Label& label) {
            for (size_t i = 0; i < products.size(); i++)
                if (products[i].IsEqual(label)) return uint32_t(i);
            products.push_back(label);
            return uint32_t(products.size() - 1);
        };
        const auto use = [&](uint32_t parent, const TDF_Label& label) {
            TDF_Label product = label;
            if (XCAFDoc_ShapeTool::IsReference(label)) XCAFDoc_ShapeTool::GetReferredShape(label, product);
            const gp_Trsf t = XCAFDoc_ShapeTool::GetLocation(label).Transformation();
            if (t.IsNegative() || std::abs(t.ScaleFactor() - 1.0) > 1e-9) throw std::runtime_error("the STEP file has a mirrored or scaled product");
            Matrix m;
            for (int r = 0; r < 3; r++)
                for (int c = 0; c < 4; c++) m[size_t(r * 4 + c)] = t.Value(r + 1, c + 1);
            out.uses.push_back(TreeUse{parent, place(product), name_of(label), m, color_of(colors, label)});
        };
        NCollection_Sequence<TDF_Label> found;
        tool(doc)->GetFreeShapes(found);
        for (const auto& label : found) use(UINT32_MAX, label);
        // `products` grows while its children are read
        for (size_t i = 0; i < products.size(); i++) {
            const TDF_Label label = products[i];
            const bool assembly = XCAFDoc_ShapeTool::IsAssembly(label);
            out.products.push_back(TreeProduct{name_of(label), assembly, color_of(colors, label)});
            if (!assembly) continue;
            NCollection_Sequence<TDF_Label> children;
            XCAFDoc_ShapeTool::GetComponents(label, children, false);
            for (const auto& child : children) use(uint32_t(i), child);
        }
        return out;
    });
}

rust::Vec<uint8_t> Document::write_product(size_t at)
{
    return guard([&] {
        STEPCAFControl_Writer writer;
        writer.SetNameMode(true);
        writer.SetColorMode(true);
        if (!writer.Transfer(products.at(at))) throw std::runtime_error("a product could not be translated to STEP");
        std::ostringstream text;
        if (writer.WriteStream(text) != IFSelect_RetDone) throw std::runtime_error("STEP could not be written");
        std::string s = text.str();
        // The same product gives the same file on every computer: without the time in the header
        for (size_t i = s.find("FILE_NAME("), end = s.find(';', i); i < end && end != std::string::npos; i++) {
            if (s[i] != 'T' || i < 11 || i + 9 > s.size() || s[i - 11] != '\'' || s[i + 9] != '\'') continue;
            s.replace(i - 10, 19, "2000-01-01T00:00:00");
            break;
        }
        rust::Vec<uint8_t> out;
        out.reserve(s.size());
        for (char c : s) out.push_back(uint8_t(c));
        return out;
    });
}

} // namespace frc
