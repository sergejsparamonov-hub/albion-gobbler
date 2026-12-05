//! Data export: CSV, JSON, XML and Excel (.xlsx).

use crate::settings::ExportFormat;
use std::path::Path;

pub struct ExportRow {
    pub time: String,
    pub character: String,
    pub change: i64,
    pub balance: i64,
}

pub fn write(path: &Path, fmt: ExportFormat, rows: &[ExportRow]) -> std::io::Result<()> {
    match fmt {
        ExportFormat::Csv => std::fs::write(path, to_csv(rows)),
        ExportFormat::Json => std::fs::write(path, to_json(rows)),
        ExportFormat::Xml => std::fs::write(path, to_xml(rows)),
        ExportFormat::Xlsx => write_xlsx(path, rows).map_err(std::io::Error::other),
    }
}

pub fn to_csv(rows: &[ExportRow]) -> String {
    let mut s = String::from("time,character,change,balance\n");
    for r in rows {
        s.push_str(&format!("{},\"{}\",{},{}\n", r.time, r.character.replace('"', "\"\""), r.change, r.balance));
    }
    s
}

fn json_escape(v: &str) -> String {
    let mut o = String::with_capacity(v.len() + 2);
    for c in v.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

pub fn to_json(rows: &[ExportRow]) -> String {
    let mut s = String::from("[\n");
    for (i, r) in rows.iter().enumerate() {
        s.push_str(&format!(
            "  {{\"time\": \"{}\", \"character\": \"{}\", \"change\": {}, \"balance\": {}}}{}\n",
            json_escape(&r.time),
            json_escape(&r.character),
            r.change,
            r.balance,
            if i + 1 < rows.len() { "," } else { "" }
        ));
    }
    s.push(']');
    s.push('\n');
    s
}

fn xml_escape(v: &str) -> String {
    v.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&apos;".to_string(),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' && c != '\r' => String::new(),
            c => c.to_string(),
        })
        .collect()
}

pub fn to_xml(rows: &[ExportRow]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<silverChanges>\n");
    for r in rows {
        s.push_str(&format!(
            "  <change time=\"{}\" character=\"{}\" amount=\"{}\" balance=\"{}\"/>\n",
            xml_escape(&r.time),
            xml_escape(&r.character),
            r.change,
            r.balance
        ));
    }
    s.push_str("</silverChanges>\n");
    s
}

fn write_xlsx(path: &Path, rows: &[ExportRow]) -> Result<(), rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Format, Workbook};
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    let ws = wb.add_worksheet();
    ws.set_name("Silver changes")?;
    for (c, h) in ["Time", "Character", "Change", "Balance"].iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &bold)?;
    }
    for (i, r) in rows.iter().enumerate() {
        let row = i as u32 + 1;
        ws.write_string(row, 0, &r.time)?;
        ws.write_string(row, 1, &r.character)?;
        ws.write_number(row, 2, r.change as f64)?;
        ws.write_number(row, 3, r.balance as f64)?;
    }
    ws.set_column_width(0, 20)?;
    ws.set_column_width(1, 22)?;
    ws.set_column_width(2, 16)?;
    ws.set_column_width(3, 18)?;
    ws.set_freeze_panes(1, 0)?;
    wb.save(path)
}

pub struct GatherExport {
    pub time: String,
    pub character: String,
    pub resource: String,
    pub tier: i64,
    pub enchant: i64,
    pub quantity: i64,
    pub note: String,
}

pub fn write_gather(path: &Path, fmt: ExportFormat, rows: &[GatherExport]) -> std::io::Result<()> {
    match fmt {
        ExportFormat::Csv => std::fs::write(path, gather_csv(rows)),
        ExportFormat::Json => std::fs::write(path, gather_json(rows)),
        ExportFormat::Xml => std::fs::write(path, gather_xml(rows)),
        ExportFormat::Xlsx => gather_xlsx(path, rows).map_err(std::io::Error::other),
    }
}

fn csv_q(v: &str) -> String {
    format!("\"{}\"", v.replace('"', "\"\""))
}

pub fn gather_csv(rows: &[GatherExport]) -> String {
    let mut s = String::from("time,character,resource,tier,enchant,quantity,note\n");
    for r in rows {
        s.push_str(&format!("{},{},{},{},{},{},{}\n", r.time, csv_q(&r.character), csv_q(&r.resource), r.tier, r.enchant, r.quantity, csv_q(&r.note)));
    }
    s
}

pub fn gather_json(rows: &[GatherExport]) -> String {
    let mut s = String::from("[\n");
    for (i, r) in rows.iter().enumerate() {
        s.push_str(&format!(
            "  {{\"time\": \"{}\", \"character\": \"{}\", \"resource\": \"{}\", \"tier\": {}, \"enchant\": {}, \"quantity\": {}, \"note\": \"{}\"}}{}\n",
            json_escape(&r.time), json_escape(&r.character), json_escape(&r.resource), r.tier, r.enchant, r.quantity, json_escape(&r.note),
            if i + 1 < rows.len() { "," } else { "" }
        ));
    }
    s.push_str("]\n");
    s
}

pub fn gather_xml(rows: &[GatherExport]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gatherLog>\n");
    for r in rows {
        s.push_str(&format!(
            "  <gather time=\"{}\" character=\"{}\" resource=\"{}\" tier=\"{}\" enchant=\"{}\" quantity=\"{}\" note=\"{}\"/>\n",
            xml_escape(&r.time), xml_escape(&r.character), xml_escape(&r.resource), r.tier, r.enchant, r.quantity, xml_escape(&r.note)
        ));
    }
    s.push_str("</gatherLog>\n");
    s
}

fn gather_xlsx(path: &Path, rows: &[GatherExport]) -> Result<(), rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Format, Workbook};
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    let ws = wb.add_worksheet();
    ws.set_name("Gathering")?;
    for (c, h) in ["Time", "Character", "Resource", "Tier", "Enchant", "Quantity", "Note"].iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &bold)?;
    }
    for (i, r) in rows.iter().enumerate() {
        let row = i as u32 + 1;
        ws.write_string(row, 0, &r.time)?;
        ws.write_string(row, 1, &r.character)?;
        ws.write_string(row, 2, &r.resource)?;
        ws.write_number(row, 3, r.tier as f64)?;
        ws.write_number(row, 4, r.enchant as f64)?;
        ws.write_number(row, 5, r.quantity as f64)?;
        ws.write_string(row, 6, &r.note)?;
    }
    for (c, w) in [20.0, 22.0, 12.0, 8.0, 9.0, 11.0, 40.0].iter().enumerate() {
        ws.set_column_width(c as u16, *w)?;
    }
    ws.set_freeze_panes(1, 0)?;
    wb.save(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<ExportRow> {
        vec![
            ExportRow { time: "2026-12-04 10:00:00".into(), character: "Bob \"The <Miner>\" & Co".into(), change: -300, balance: 700 },
            ExportRow { time: "2026-12-04 10:01:00".into(), character: "Ann".into(), change: 500, balance: 1200 },
        ]
    }

    #[test]
    fn csv_quotes() {
        let c = to_csv(&rows());
        assert!(c.starts_with("time,character,change,balance\n"));
        assert!(c.contains("\"Bob \"\"The <Miner>\"\" & Co\",-300,700"));
    }

    #[test]
    fn json_is_escaped_and_valid_shape() {
        let j = to_json(&rows());
        assert!(j.contains("\\\"The <Miner>\\\""));
        assert!(j.trim_start().starts_with('[') && j.trim_end().ends_with(']'));
        assert_eq!(j.matches("},").count(), 1); // comma only between the two rows
        assert_eq!(to_json(&[]).trim(), "[\n]");
    }

    #[test]
    fn xml_is_escaped() {
        let x = to_xml(&rows());
        assert!(x.contains("Bob &quot;The &lt;Miner&gt;&quot; &amp; Co"));
        assert!(x.contains("amount=\"-300\""));
        assert!(x.ends_with("</silverChanges>\n"));
    }

    #[test]
    fn xlsx_is_a_zip_file() {
        let path = std::env::temp_dir().join("silver-gobbler-export-test.xlsx");
        write(&path, ExportFormat::Xlsx, &rows()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        assert!(bytes.len() > 1000);
    }

    #[test]
    fn gather_exports_escape_and_shape() {
        let rows = vec![GatherExport { time: "2026-12-04 10:00:00".into(), character: "Bob".into(), resource: "hide".into(), tier: 5, enchant: 1, quantity: 120, note: "say \"hi\" <x>".into() }];
        assert!(gather_csv(&rows).contains("\"hide\",5,1,120,\"say \"\"hi\"\" <x>\""));
        assert!(gather_json(&rows).contains("\\\"hi\\\""));
        assert!(gather_xml(&rows).contains("say &quot;hi&quot; &lt;x&gt;"));
    }
}
