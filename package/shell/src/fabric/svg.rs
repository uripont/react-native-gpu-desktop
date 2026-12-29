//! react-native-svg's elements. Each is a node of the arena that only holds
//! what it is; the outermost `<svg>` is drawn as an image, whose markup is
//! written from the nodes below it whenever one of them changes.

use std::collections::BTreeMap;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::Value;

use super::apply::shared_source;
use super::{FabricState, ImageRef};
use crate::scene::ImageSource;

/// The element name of text between tags, which its `text` attribute holds.
const TEXT: &str = "#text";

/// `resizeMode: 'stretch'`: the markup already has the size of the box.
const STRETCH: u8 = 2;

/// SVG names in camel case. All others are dashed.
const CAMEL_CASE: [&str; 45] = [
    "attributeName",
    "baseFrequency",
    "clipPathUnits",
    "diffuseConstant",
    "edgeMode",
    "filterUnits",
    "gradientTransform",
    "gradientUnits",
    "kernelMatrix",
    "kernelUnitLength",
    "lengthAdjust",
    "limitingConeAngle",
    "markerHeight",
    "markerUnits",
    "markerWidth",
    "maskContentUnits",
    "maskUnits",
    "numOctaves",
    "pathLength",
    "patternContentUnits",
    "patternTransform",
    "patternUnits",
    "pointsAtX",
    "pointsAtY",
    "pointsAtZ",
    "preserveAlpha",
    "preserveAspectRatio",
    "primitiveUnits",
    "refX",
    "refY",
    "specularConstant",
    "specularExponent",
    "spreadMethod",
    "startOffset",
    "stdDeviation",
    "stitchTiles",
    "surfaceScale",
    "tableValues",
    "targetX",
    "targetY",
    "textLength",
    "viewBox",
    "xChannelSelector",
    "yChannelSelector",
    "zoomAndPan",
];

/// One element: its name, and its attributes by their SVG names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SvgElement {
    name: String,
    attributes: BTreeMap<String, String>,
}

impl SvgElement {
    /// From the props of a react-native-svg component, as JSON.
    pub(super) fn new(name: &str, props: &str) -> Self {
        let mut element = SvgElement {
            name: name.to_owned(),
            ..Self::default()
        };
        match serde_json::from_str::<Value>(props) {
            Ok(Value::Object(props)) => {
                for (name, value) in &props {
                    element.set(name, value);
                }
            }
            _ => log::warn!("the attributes of an svg <{name}> are not a JSON object"),
        }
        element
    }

    /// Set one prop. False for one that is no attribute.
    pub(super) fn set(&mut self, prop: &str, value: &Value) -> bool {
        let name = attribute_name(prop);
        let Some(value) = attribute_value(&name, value) else {
            return false;
        };
        self.attributes.insert(name, value);
        true
    }
}

fn attribute_name(prop: &str) -> String {
    if CAMEL_CASE.contains(&prop) {
        return prop.to_owned();
    }
    if prop == "xlinkHref" {
        return "href".to_owned();
    }
    let mut name = String::with_capacity(prop.len() + 2);
    for c in prop.chars() {
        if c.is_ascii_uppercase() {
            name.push('-');
        }
        name.push(c.to_ascii_lowercase());
    }
    name
}

/// A prop's value as SVG writes it.
fn attribute_value(name: &str, value: &Value) -> Option<String> {
    const COLORS: [&str; 6] = [
        "fill",
        "stroke",
        "color",
        "stop-color",
        "flood-color",
        "lighting-color",
    ];
    match value {
        Value::String(text) => Some(text.clone()),
        // A color that React Native has read already: 0xAARRGGBB, perhaps as
        // a signed number.
        Value::Number(n) if COLORS.contains(&name) => {
            let argb = n.as_f64()? as i64 as u32;
            let [a, r, g, b] = argb.to_be_bytes();
            Some(format!("rgba({r},{g},{b},{})", f32::from(a) / 255.0))
        }
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Array(items) => {
            let items: Option<Vec<_>> = items.iter().map(|v| attribute_value(name, v)).collect();
            Some(items?.join(" "))
        }
        Value::Null | Value::Object(_) => None,
    }
}

impl FabricState {
    /// Write the markup of every drawing again. Called when a change to an
    /// element left `svg_dirty` set.
    pub(crate) fn draw_svgs(&mut self) {
        let is_element = |tag: &i32| self.nodes.get(tag).is_some_and(|n| n.svg.is_some());
        let drawings: Vec<_> = self
            .nodes
            .iter()
            .filter(|(_, node)| node.svg.is_some() && !is_element(&node.parent))
            .map(|(&tag, node)| (tag, self.svg_image(tag, node.frame)))
            .collect();
        for (tag, source) in drawings {
            if let Some(node) = self.nodes.get_mut(&tag) {
                let old = node.img.as_ref().map(|img| &img.source);
                node.img = Some(ImageRef {
                    source: shared_source(old, &source),
                    resize_mode: STRETCH,
                    tint: 0,
                });
            }
        }
    }

    /// The drawing at `tag`, in a box of the size of `frame`.
    fn svg_image(&self, tag: i32, [.., width, height]: [f32; 4]) -> ImageSource {
        let mut markup = String::from("data:image/svg+xml;base64,");
        let mut xml = String::new();
        self.write_element(tag, Some([width, height]), &mut xml);
        BASE64.encode_string(xml, &mut markup);
        ImageSource::plain(&markup)
    }

    /// `size` is given for the outermost element only.
    fn write_element(&self, tag: i32, size: Option<[f32; 2]>, out: &mut String) {
        let Some(node) = self.nodes.get(&tag) else {
            return;
        };
        let Some(SvgElement { name, attributes }) = &node.svg else {
            return;
        };
        if name == TEXT {
            escape(attributes.get("text").map_or("", String::as_str), out);
            return;
        }
        *out += "<";
        *out += name;
        if let Some([width, height]) = size {
            *out += &format!(
                r#" xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}""#
            );
            // What the library draws text with when nothing else is said.
            for (default, value) in [("font-family", "Inter"), ("font-size", "12")] {
                if !attributes.contains_key(default) {
                    *out += &format!(r#" {default}="{value}""#);
                }
            }
        }
        for (key, value) in attributes {
            let sized = size.is_some() && matches!(key.as_str(), "width" | "height" | "xmlns");
            if sized || !is_name(key) {
                continue;
            }
            *out += " ";
            *out += key;
            *out += "=\"";
            match (name.as_str(), key.as_str()) {
                ("image", "href") => *out += &image_href(value),
                _ => escape(value, out),
            }
            *out += "\"";
        }
        *out += ">";
        for &child in &node.children {
            self.write_element(child, None, out);
        }
        *out += "</";
        *out += name;
        *out += ">";
    }
}

/// The picture of an `<image>`, inlined: markup itself reads no files.
fn image_href(uri: &str) -> String {
    match crate::paint::images::load_bytes(uri) {
        // The type is found from the content.
        Ok(bytes) => format!("data:text/plain;base64,{}", BASE64.encode(bytes)),
        Err(e) => {
            log::warn!("cannot draw an <Image> in an svg: {e}");
            String::new()
        }
    }
}

/// Whether text can be the name of an attribute.
fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Text as XML writes it, without the characters XML cannot hold.
fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => *out += "&amp;",
            '<' => *out += "&lt;",
            '>' => *out += "&gt;",
            '"' => *out += "&quot;",
            '\t' | '\n' | '\r' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::Mutation;
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    /// The markup of the drawing at `tag`.
    fn markup_of(state: &FabricState, tag: i32) -> (String, Arc<ImageSource>) {
        let source = state.nodes[&tag].img.as_ref().unwrap().source.clone();
        let encoded = source.uri.split_once(',').unwrap().1;
        let xml = String::from_utf8(BASE64.decode(encoded).unwrap()).unwrap();
        (xml, source)
    }

    fn element(tag: i32, name: &str, props: Value) -> Mutation {
        Mutation {
            svg: Some(SvgElement::new(name, &props.to_string())),
            ..view(tag, [0.0, 0.0, 40.0, 20.0])
        }
    }

    /// `<Svg viewBox><Circle/><Text>a & b</Text></Svg>` at tags 2, 3, 4, 5.
    fn drawing() -> FabricState {
        let mut s = state();
        for m in [
            element(2, "svg", json!({ "viewBox": "0 0 4 2", "width": "1em" })),
            element(
                3,
                "circle",
                json!({ "r": 1, "strokeWidth": 0.5, "fill": 0x80ff_0000_u32 }),
            ),
            element(4, "text", json!({ "fontSize": 3 })),
            element(5, TEXT, json!({ "text": "a & b" })),
            insert(4, 5, 0),
            insert(2, 3, 0),
            insert(2, 4, 1),
            insert(1, 2, 0),
        ] {
            s.apply_owned(&m);
        }
        s.rebuild_flat();
        s
    }

    #[test]
    fn a_drawing_is_one_image_written_from_its_elements() {
        let s = drawing();
        let (xml, _) = markup_of(&s, 2);
        assert_eq!(
            xml,
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20""#,
                r#" font-family="Inter" font-size="12" viewBox="0 0 4 2">"#,
                r#"<circle fill="rgba(255,0,0,0.5019608)" r="1" stroke-width="0.5"></circle>"#,
                r#"<text font-size="3">a &amp; b</text></svg>"#,
            )
        );
        assert_eq!(s.flat.unwrap().paint.images.len(), 1);
    }

    #[test]
    fn a_change_below_writes_the_drawing_again_and_nothing_else_does() {
        let mut s = drawing();
        let (_, before) = markup_of(&s, 2);
        s.apply_owned(&view(9, [0.0; 4]));
        s.rebuild_flat();
        assert!(Arc::ptr_eq(&before, &markup_of(&s, 2).1));

        s.apply_animated(3, &json!({ "strokeWidth": 2 }));
        s.rebuild_flat();
        assert!(markup_of(&s, 2).0.contains(r#"stroke-width="2""#));

        s.apply_owned(&remove(2, 3));
        s.apply_owned(&delete(3));
        s.rebuild_flat();
        assert!(!markup_of(&s, 2).0.contains("circle"));
    }

    #[test]
    fn values_are_written_as_svg_reads_them() {
        let element = SvgElement::new(
            "path",
            &json!({
                "strokeDasharray": [5, 10], "gradientUnits": "userSpaceOnUse",
                "xlinkHref": "#a", "stroke": -16_777_216, "style": {}, "d": null,
            })
            .to_string(),
        );
        let attributes: Vec<_> = element
            .attributes
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        assert_eq!(
            attributes,
            [
                ("gradientUnits", "userSpaceOnUse"),
                ("href", "#a"),
                ("stroke", "rgba(0,0,0,1)"),
                ("stroke-dasharray", "5 10"),
            ]
        );
    }
}
