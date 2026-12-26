use binxml::Element;
use quoting::escape;

pub const LIMIT: usize = 8 * 1024 * 1024;

pub fn string(out: &mut Vec<u8>, text: &str) {
    out.push(34);
    escape(out, text.as_bytes(), false);
    out.push(34);
}

#[derive(Clone, Copy)]
pub enum Format {
    Xml,
    Json,
    Sigma,
}

pub fn record(
    out: &mut Vec<u8>,
    mode: Format,
    file: &str,
    offset: u64,
    id: u64,
    written: u64,
    tree: &Element,
    partial: bool,
) -> Result<(), &'static str> {
    out.clear();
    if matches!(mode, Format::Sigma) {
        crate::sigma::record(out, file, offset, id, written, tree)?;
    } else if matches!(mode, Format::Xml) {
        if binxml::line(out, tree, partial) {
            return Ok(());
        } else {
            return Err("output limit");
        }
    } else {
        if partial {
            out.extend_from_slice(b"{\"partial\":true,\"file\":");
        } else {
            out.extend_from_slice(b"{\"file\":");
        }
        string(out, file);
        out.extend_from_slice(
            format!(
                ",\"offset\":\"{}\",\"id\":\"{}\",\"written\":\"{}\",\"tree\":",
                offset,
                id,
                binxml::filetime(written)
            )
            .as_bytes(),
        );
        if !binxml::json_line(out, tree) {
            return Err("output limit");
        }
        return Ok(());
    }
    out.push(10);
    if out.len() <= LIMIT {
        Ok(())
    } else {
        Err("output limit")
    }
}
