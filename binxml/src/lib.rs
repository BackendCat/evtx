mod decode;
mod names;
pub use names::name_hash;
mod template;
pub use decode::{Chunk, Decoded};
pub use value::{Marks, control, filetime};
mod cursor;
mod value;

pub type Fault = (usize, &'static str);
pub type Read<T> = Result<T, Fault>;

pub use document::{Element, Node, json_line, line};
