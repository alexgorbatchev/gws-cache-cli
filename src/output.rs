use cli_command_kit::{Mode, display_message};
use comfy_table::{ContentLineStyle, LineStyle, TableStyle, presets::UTF8_FULL_CONDENSED};
use std::io::{self, Write};

fn terminal_text(message: &str) -> String {
    display_message(message)
        .replace(['\n', '\r', '\t'], " ")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// One rule under the header and none between rows.
const STYLE: TableStyle = UTF8_FULL_CONDENSED
    .header_lines(ContentLineStyle::new('│', '│', '│'))
    .header_separator(LineStyle::new('├', '─', '┼', '┤'))
    .content_lines(ContentLineStyle::new('│', '│', '│'));

#[derive(Clone, Copy)]
pub enum Tag {
    Ok,
    Warn,
    Error,
}

pub fn status(out: &mut dyn Write, mode: Mode, tag: Tag, message: &str) -> io::Result<()> {
    let tag = match (tag, mode) {
        (Tag::Ok, Mode::Human) => "[OK]",
        (Tag::Ok, Mode::Agent) => "OK:",
        (Tag::Warn, Mode::Human) => "[WARN]",
        (Tag::Warn, Mode::Agent) => "WARN:",
        (Tag::Error, Mode::Human) => "[ERROR]",
        (Tag::Error, Mode::Agent) => "ERR:",
    };
    writeln!(out, "{tag} {}", terminal_text(message))
}
/// A status line for stderr, where it cannot corrupt results.
pub fn progress(err: &mut dyn Write, mode: Mode, message: &str) -> io::Result<()> {
    let prefix = if mode == Mode::Agent {
        ""
    } else {
        "[gws-cache] "
    };
    writeln!(err, "{prefix}{}", terminal_text(message))
}
pub fn rows(
    out: &mut dyn Write,
    mode: Mode,
    headers: &[&str],
    rows: Vec<Vec<String>>,
    empty: &str,
) -> io::Result<()> {
    if rows.is_empty() {
        return writeln!(out, "{empty}");
    }
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .map(|row| row.into_iter().map(|v| terminal_text(&v)).collect())
        .collect();
    if mode == Mode::Agent {
        for row in rows {
            writeln!(
                out,
                "{}",
                headers
                    .iter()
                    .zip(row)
                    .map(|(key, value)| format!("{key}:{value}"))
                    .collect::<Vec<_>>()
                    .join("\t")
            )?;
        }
    } else {
        let mut table = comfy_table::Table::new();
        let width = cli_command_kit::terminal_width();
        table
            .load_style(STYLE)
            .set_content_arrangement(comfy_table::ContentArrangement::Dynamic)
            .set_width(if width == 0 {
                100
            } else {
                u16::try_from(width).unwrap_or(u16::MAX)
            })
            .set_header(headers.iter().map(|h| h.replace('_', " ").to_uppercase()));
        for row in rows {
            table.add_row(row);
        }
        writeln!(out, "{table}")?;
    }
    Ok(())
}
pub fn json(out: &mut dyn Write, value: &impl serde::Serialize) -> Result<(), crate::Error> {
    serde_json::to_writer_pretty(&mut *out, value)?;
    writeln!(out)?;
    Ok(())
}
