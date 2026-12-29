//! One STEP file from several. The solids stay as their file has them, byte for byte; only the numbers of the entities
//! change. This is much faster than a translation of large maker files, and it loses no colour, name or exact surface.

use crate::protocol::Node;
use frc_model::Transform;
use std::fmt::Write as _;

/// A product of a file: its definition and its shape
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    definition: u64,
    shape: u64,
}

pub struct Merge {
    out: Vec<u8>,
    last: u64,
}

/// Text of ISO 10303-21
fn quoted(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            c if c.is_control() => out.push(' '),
            c => {
                out.push_str("\\X2\\");
                c.encode_utf16(&mut [0; 2]).iter().for_each(|u| { let _ = write!(out, "{u:04X}"); });
                out.push_str("\\X0\\");
            }
        }
    }
    out + "'"
}

/// Like `write!`, but a large file has millions of them
fn number(out: &mut Vec<u8>, mut n: u64) {
    let (mut digits, mut at) = ([0u8; 20], 20);
    loop {
        at -= 1;
        digits[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(&digits[at..]);
}

fn real(v: f64) -> String {
    let s = format!("{:.12}", if v == 0.0 { 0.0 } else { v });
    let s = s.trim_end_matches('0');
    s.to_owned()
}

impl Merge {
    pub fn new(size: usize) -> Merge {
        let mut out = Vec::with_capacity(size + 65536);
        out.extend_from_slice(b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('FRCDesign robot'),'2;1');\nFILE_NAME('robot','',(''),(''),'FRCDesign','FRCDesign','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n");
        Merge { out, last: 0 }
    }

    /// Adds the entities of a file. Returns the products that are in no assembly of that file, in their order.
    pub fn add(&mut self, file: &[u8]) -> Result<Vec<Root>, String> {
        let find = |from: usize, word: &[u8]| file[from..].windows(word.len()).position(|w| w == word).map(|i| from + i + word.len());
        let start = find(0, b"ENDSEC;").and_then(|i| find(i, b"DATA;")).ok_or("the STEP file has no data")?;
        let (base, undo) = (self.last, (self.out.len(), self.last));
        let mut definitions = vec![];
        let (mut inside, mut shapes, mut pairs) = (vec![], vec![], vec![]);
        // The entity that is being read: its number, where its text starts, and the entities it names
        let (mut id, mut text, mut names) = (0, 0, Vec::<u64>::new());
        let (mut i, mut copied) = (start, start);
        let mut ended = false;
        while i < file.len() {
            match file[i] {
                b'\'' => {
                    // Two quotes are one in the text; the second one starts the next text here, with the same result
                    i += 1 + file[i + 1..].iter().position(|c| *c == b'\'').ok_or("a text in the STEP file has no end")?;
                }
                b'/' if file.get(i + 1) == Some(&b'*') => {
                    i += 3 + file[i + 2..].windows(2).position(|w| w == b"*/").ok_or("a comment in the STEP file has no end")?;
                }
                b'#' => {
                    let mut n = 0u64;
                    let first = i + 1;
                    let mut end = first;
                    while let Some(d) = file.get(end).filter(|c| c.is_ascii_digit()) {
                        n = n.wrapping_mul(10).wrapping_add(u64::from(d - b'0'));
                        end += 1;
                    }
                    if end == first || end - first > 18 {
                        return Err("the STEP file has a wrong entity number".into());
                    }
                    let n = n + base;
                    self.out.extend_from_slice(&file[copied..first]);
                    number(&mut self.out, n);
                    copied = end;
                    if id == 0 {
                        (id, text) = (n, end);
                        self.last = self.last.max(n);
                    } else if names.len() < 4 {
                        names.push(n);
                    }
                    i = end;
                    continue;
                }
                b';' => {
                    if id == 0 {
                        let word = file[..i].trim_ascii_end();
                        if word.ends_with(b"ENDSEC") {
                            ended = true;
                            break;
                        }
                    } else {
                        let body = file[text..i].trim_ascii_start().strip_prefix(b"=").unwrap_or_default().trim_ascii_start();
                        let word = &body[..body.iter().position(|c| *c == b'(' || c.is_ascii_whitespace()).unwrap_or(0)];
                        match (word, &names[..]) {
                            (b"PRODUCT_DEFINITION" | b"PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS", _) => definitions.push(id),
                            (b"NEXT_ASSEMBLY_USAGE_OCCURRENCE", [_, child, ..]) => inside.push(*child),
                            (b"PRODUCT_DEFINITION_SHAPE", [of, ..]) => shapes.push((id, *of)),
                            (b"SHAPE_DEFINITION_REPRESENTATION", [of, shape, ..]) => pairs.push((*of, *shape)),
                            _ => {}
                        }
                    }
                    (id, names) = (0, { names.clear(); names });
                }
                _ => {}
            }
            i += 1;
        }
        if !ended {
            (self.last, _) = (undo.1, self.out.truncate(undo.0));
            return Err("the STEP file is not complete".into());
        }
        let end = i - b"ENDSEC".len();
        self.out.extend_from_slice(&file[copied..end.max(copied)]);
        inside.sort_unstable();
        definitions.sort_unstable();
        let roots = definitions.into_iter().filter(|d| inside.binary_search(d).is_err()).filter_map(|definition| {
            let shape = shapes.iter().filter(|s| s.1 == definition).find_map(|s| pairs.iter().find(|p| p.0 == s.0))?.1;
            Some(Root { definition, shape })
        });
        let roots: Vec<Root> = roots.collect();
        if roots.is_empty() {
            (self.last, _) = (undo.1, self.out.truncate(undo.0));
            return Err("the STEP file has no product with a shape".into());
        }
        Ok(roots)
    }

    fn line(&mut self, text: std::fmt::Arguments) -> u64 {
        self.last += 1;
        let _ = std::io::Write::write_fmt(&mut self.out, format_args!("#{} = {text};\n", self.last));
        self.last
    }

    fn axis(&mut self, t: &Transform) -> u64 {
        let [x, y, z] = t.at.map(real);
        let at = self.line(format_args!("CARTESIAN_POINT('',({x},{y},{z}))"));
        let [z, x] = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]].map(|v| {
            let [a, b, c] = t.direction(v).map(real);
            self.line(format_args!("DIRECTION('',({a},{b},{c}))"))
        });
        self.line(format_args!("AXIS2_PLACEMENT_3D('',#{at},#{z},#{x})"))
    }

    /// Adds the assemblies and ends the file. `products` has the roots of each product and their place in it; the numbers of
    /// `nodes` are first the products and then earlier nodes. The last node is the robot.
    pub fn finish(mut self, products: &[(Vec<Root>, Transform)], nodes: &[Node]) -> Vec<u8> {
        self.out.push(b'\n');
        let app = self.line(format_args!("APPLICATION_CONTEXT('core data for automotive mechanical design processes')"));
        self.line(format_args!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"));
        let of_product = self.line(format_args!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
        let of_definition = self.line(format_args!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
        let mm = self.line(format_args!("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )"));
        let rad = self.line(format_args!("( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )"));
        let sr = self.line(format_args!("( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )"));
        let near = self.line(format_args!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#{mm},'distance_accuracy_value','confusion accuracy')"));
        let context = self.line(format_args!(
            "( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{near})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr})) REPRESENTATION_CONTEXT('Context','3D') )"
        ));
        let origin = self.axis(&Transform::default());
        let mut made: Vec<Root> = vec![];
        for node in nodes {
            // Every root of every child with its place
            let mut children = vec![];
            for c in &node.children {
                match products.get(c.index) {
                    Some((roots, place)) => children.extend(roots.iter().map(|r| (*r, &c.name, c.transform.then_local(place)))),
                    None => children.push((made[c.index - products.len()], &c.name, c.transform)),
                }
            }
            let places: Vec<u64> = children.iter().map(|c| self.axis(&c.2)).collect();
            let name = quoted(&node.name);
            let product = self.line(format_args!("PRODUCT({name},{name},'',(#{of_product}))"));
            self.line(format_args!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"));
            let formation = self.line(format_args!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
            let definition = self.line(format_args!("PRODUCT_DEFINITION('design','',#{formation},#{of_definition})"));
            let own = self.line(format_args!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
            let items: String = places.iter().map(|p| format!(",#{p}")).collect();
            let shape = self.line(format_args!("SHAPE_REPRESENTATION({name},(#{origin}{items}),#{context})"));
            self.line(format_args!("SHAPE_DEFINITION_REPRESENTATION(#{own},#{shape})"));
            for (n, ((child, name, _), place)) in children.iter().zip(&places).enumerate() {
                let name = quoted(name);
                let used = self.line(format_args!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('{}',{name},'',#{definition},#{},$)", n + 1, child.definition));
                let placed = self.line(format_args!("PRODUCT_DEFINITION_SHAPE('Placement','Placement of an item',#{used})"));
                let moved = self.line(format_args!("ITEM_DEFINED_TRANSFORMATION('','',#{origin},#{place})"));
                let relation = self.line(format_args!(
                    "( REPRESENTATION_RELATIONSHIP('','',#{},#{shape}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{moved}) SHAPE_REPRESENTATION_RELATIONSHIP() )",
                    child.shape
                ));
                self.line(format_args!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{relation},#{placed})"));
            }
            made.push(Root { definition, shape });
        }
        self.out.extend_from_slice(b"ENDSEC;\nEND-ISO-10303-21;\n");
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Child;

    const FILE: &str = "ISO-10303-21;\nHEADER;\nFILE_NAME('DATA; #1');\nENDSEC;\nDATA;\n#5=PRODUCT('it''s #7; x','',(#9));\n#10 = PRODUCT_DEFINITION('design','',#5,#9);/* #1; */\n\
        #11=PRODUCT_DEFINITION('d','',#5,#9);#12=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','a','',#10,#11,$);\n#13=PRODUCT_DEFINITION_SHAPE('','',#10);\n\
        #14=SHAPE_REPRESENTATION('',(#5),#9);\n#15=SHAPE_DEFINITION_REPRESENTATION(#13,\n #14);\nENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn numbers_move_and_texts_stay() {
        let file = FILE;
        let mut m = Merge::new(0);
        assert_eq!(m.add(file.as_bytes()).unwrap(), [Root { definition: 10, shape: 14 }]);
        let second = m.add(file.as_bytes()).unwrap();
        assert_eq!(second, [Root { definition: 25, shape: 29 }]);
        let node = Node { name: "Şase's".into(), children: vec![Child { name: "a".into(), index: 0, transform: Transform::default() }] };
        let text = String::from_utf8(m.finish(&[(second, Transform::default())], &[node])).unwrap();
        assert!(text.contains("#20=PRODUCT('it''s #7; x','',(#24));") && text.contains("/* #1; */") && text.contains("#30=SHAPE_DEFINITION_REPRESENTATION(#28,\n #29)"));
        assert!(text.contains("PRODUCT('\\X2\\015E\\X0\\ase''s'") && text.matches("ENDSEC").count() == 2 && text.contains(",#25,$)"));
    }

    #[test]
    fn a_damaged_file_leaves_no_trace() {
        let mut m = Merge::new(0);
        let before = m.out.len();
        assert!(m.add(&FILE.as_bytes()[..300]).is_err());
        assert!(m.add(b"ISO-10303-21;ENDSEC;DATA;#1=POINT();ENDSEC;").is_err());
        assert_eq!((m.out.len(), m.last), (before, 0));
    }
}
