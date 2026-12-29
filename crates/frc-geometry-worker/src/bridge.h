#pragma once
#include "rust/cxx.h"
#include <TDF_Label.hxx>
#include <TDocStd_Document.hxx>
#include <TopoDS_Shape.hxx>
#include <array>
#include <memory>
#include <vector>

namespace frc {

using Point = std::array<double, 3>;
/// Rows of a 3 x 4 matrix
using Matrix = std::array<double, 12>;

struct Segment;
struct SolidData;
struct ViewData;
struct Tree;

struct Shape {
    TopoDS_Shape shape;
    /// For each face in the order of `mesh`: 0 without a colour, else 0x1rrggbb. Empty for shapes that were made here.
    std::vector<uint32_t> colors;
};

/// Faces from closed outlines. The segments of one wire are consecutive; the first wire of a face is the outer one.
std::unique_ptr<Shape> faces(rust::Slice<const Segment> segments, Point origin, Point normal);
std::unique_ptr<Shape> extrude(const Shape& faces, Point direction);
std::unique_ptr<Shape> revolve(const Shape& faces, Point origin, Point axis, double angle);
std::unique_ptr<Shape> moved(const Shape& s, Matrix m);
std::unique_ptr<Shape> mirrored(const Shape& s, Point at, Point normal);
/// Several shapes as one, without a boolean operation
std::unique_ptr<Shape> group();
void add(Shape& group, const Shape& s);
/// The same, and every face of `s` gets the colour. All shapes of a group must come this way.
void add_colored(Shape& group, const Shape& s, uint32_t color);
/// 0 cut, 1 fuse, 2 common. The shapes in the group `tools` are separate arguments.
std::unique_ptr<Shape> boolean(uint8_t op, const Shape& a, const Shape& tools);
/// Volume that both shapes have
double shared_volume(const Shape& a, const Shape& b);
/// Edges by selector: 0 all, 1 parallel to `points[0]`, 2 through one of the points. Then a round or a chamfer.
std::unique_ptr<Shape> blend(const Shape& s, bool chamfer, uint8_t selector, rust::Slice<const double> points, double size);
/// Low and high corner
std::array<double, 6> bounds(const Shape& s);
/// An empty text if every shape is a valid solid
rust::String fault(const Shape& s);
/// Without `linear` there are only the faces and the measures. Edges shorter than `shortest` are left out; a face without triangles is an error unless `loose`
SolidData mesh(const Shape& s, double linear, double angular, double shortest, bool loose);
/// Edges as a viewer in the direction `to` sees them, on a plane with the direction `x` to the right
ViewData view(const Shape& s, Point to, Point x);
/// `loose` accepts surfaces without a solid
std::unique_ptr<Shape> read_step(rust::Slice<const uint8_t> data, bool loose);
/// The same shape in the format of OCCT, which is read much faster than STEP
rust::Vec<uint8_t> pack(const Shape& s);
std::unique_ptr<Shape> unpack(rust::Slice<const uint8_t> data);

/// STEP document with names, colours, tree and shared parts (XCAF)
struct Document {
    Handle(TDocStd_Document) doc;
    std::vector<TDF_Label> products;
    Document();
    ~Document();
    size_t add_part(rust::Str name, const Shape& s, std::array<double, 3> color);
    size_t add_assembly(rust::Str name);
    void add_child(size_t parent, size_t child, rust::Str name, Matrix m);
    rust::Vec<uint8_t> write_step();
    /// All products of a document that was read, and where they are used. A product that is used often is there once.
    Tree tree();
    /// One product alone, with its colours
    rust::Vec<uint8_t> write_product(size_t at);
};
std::unique_ptr<Document> document();
std::unique_ptr<Document> open_step(rust::Slice<const uint8_t> data);
/// OCCT writes statistics to stdout, which carries the answers of this process
void quiet();

} // namespace frc
