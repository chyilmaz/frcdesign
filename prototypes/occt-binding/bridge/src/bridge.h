#pragma once
#include "rust/cxx.h"
#include <TDF_Label.hxx>
#include <TDocStd_Document.hxx>
#include <TopoDS_Shape.hxx>
#include <array>
#include <memory>
#include <utility>
#include <vector>

namespace frc {

struct EdgeInfo;
struct LeafInfo;
struct MeshData;
struct SolidInfo;

struct Shape {
    TopoDS_Shape shape;
    std::vector<std::pair<uint64_t, uint64_t>> history; // new face, source face
};

std::unique_ptr<Shape> cuboid(std::array<double, 3> size, std::array<double, 3> at);
/// Box from `at` along +X, +Y and +Z. Checks its input and the finished solid, unlike `cuboid`.
std::unique_ptr<Shape> build_box(std::array<double, 3> size, std::array<double, 3> at);
std::unique_ptr<Shape> cylinder(double r, double h, std::array<double, 3> at);
std::unique_ptr<Shape> boolean(uint8_t op, const Shape& a, const Shape& b);
std::unique_ptr<Shape> fillet(const Shape& s, rust::Slice<const uint64_t> edges, double radius);
std::unique_ptr<Shape> chamfer(const Shape& s, rust::Slice<const uint64_t> edges, double distance);
std::unique_ptr<Shape> mirror(const Shape& s, std::array<double, 3> at, std::array<double, 3> normal);
std::unique_ptr<Shape> merge(const Shape& s);
double volume(const Shape& s);
rust::Vec<EdgeInfo> edges(const Shape& s);
rust::Vec<uint64_t> history(const Shape& s);
MeshData mesh(const Shape& s, double linear, double angular);
/// Exact measures. The faces are in the order of the triangles that `mesh` gives; call it after `mesh`.
SolidInfo inspect(const Shape& s);

/// Document with names, tree and shared parts (XCAF)
struct Document {
    Handle(TDocStd_Document) doc;
    std::vector<TDF_Label> products;
    Document();
    ~Document();
    size_t add_part(rust::Str name, const Shape& s);
    size_t add_assembly(rust::Str name);
    void add_child(size_t parent, size_t child, rust::Str name, std::array<double, 3> at, double turn);
    rust::Vec<uint8_t> write_step();
    void read_step(rust::Slice<const uint8_t> data);
    rust::Vec<LeafInfo> leaves() const;
};
std::unique_ptr<Document> document();

} // namespace frc
