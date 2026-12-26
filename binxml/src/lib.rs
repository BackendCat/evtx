mod decode;
mod names;
pub use names::name_hash;
mod template;
pub use decode::Chunk;
pub use value::filetime;
mod cursor;
mod value;

pub type Fault = (usize, &'static str);
pub type Read<T> = Result<T, Fault>;

pub enum Node {
    Text(String),
    Element(Element),
}

pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}
