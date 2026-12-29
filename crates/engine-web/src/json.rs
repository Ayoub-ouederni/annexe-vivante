//! Just enough JSON to answer the page.

use alloc::vec::Vec;

pub enum Json {
    Bool(bool),
    Number(usize),
    /// UTF-8, or close to it: invalid bytes are replaced.
    Text(Vec<u8>),
    List(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
}

impl From<&[u8]> for Json {
    fn from(text: &[u8]) -> Self {
        Json::Text(text.to_vec())
    }
}

impl From<&str> for Json {
    fn from(text: &str) -> Self {
        text.as_bytes().into()
    }
}

impl From<usize> for Json {
    fn from(number: usize) -> Self {
        Json::Number(number)
    }
}

impl FromIterator<Json> for Json {
    fn from_iter<T: IntoIterator<Item = Json>>(items: T) -> Self {
        Json::List(items.into_iter().collect())
    }
}

impl Json {
    pub fn write(&self) -> Vec<u8> {
        let mut output = Vec::new();
        self.write_to(&mut output);
        output
    }

    fn write_to(&self, output: &mut Vec<u8>) {
        match self {
            Json::Bool(true) => output.extend_from_slice(b"true"),
            Json::Bool(false) => output.extend_from_slice(b"false"),
            Json::Number(number) => output.extend_from_slice(alloc::format!("{number}").as_bytes()),
            Json::Text(text) => write_text(text, output),
            Json::List(items) => {
                output.push(b'[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        output.push(b',');
                    }
                    item.write_to(output);
                }
                output.push(b']');
            }
            Json::Object(fields) => {
                output.push(b'{');
                for (i, (name, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        output.push(b',');
                    }
                    write_text(name.as_bytes(), output);
                    output.push(b':');
                    value.write_to(output);
                }
                output.push(b'}');
            }
        }
    }
}

fn write_text(text: &[u8], output: &mut Vec<u8>) {
    output.push(b'"');
    for c in alloc::string::String::from_utf8_lossy(text).chars() {
        match c {
            '"' | '\\' => output.extend_from_slice(&[b'\\', c as u8]),
            '\0'..='\x1f' => output.extend_from_slice(alloc::format!("\\u{:04x}", c as u32).as_bytes()),
            _ => output.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    output.push(b'"');
}
