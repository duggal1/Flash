//! A small editable grid for the local Sheets window. The rows are the source of truth.
use super::{json, Mac, Value};
use std::collections::HashSet;

fn row(item: &Value) -> Option<Vec<String>> {
    if item[0] != "text" {
        return None;
    }
    let (number, cells) = item[1].as_str()?.strip_prefix("Row ")?.split_once(": ")?;
    number.parse::<usize>().ok()?;
    Some(cells.split('|').map(|v| v.trim().to_owned()).collect())
}
fn address(s: &str) -> Option<(usize, usize)> {
    let cell = s.split(':').next()?;
    let col = cell.bytes().next()?.to_ascii_uppercase();
    if !col.is_ascii_uppercase() {
        return None;
    }
    if cell.len() == 1 && s.contains(':') {
        return Some((0, (col - b'A') as usize));
    }
    let n = cell[1..].parse::<usize>().ok()?;
    (1..=1000)
        .contains(&n)
        .then_some((n - 1, (col - b'A') as usize))
}

impl Mac {
    pub(super) fn visible_row(&self, item: &Value) -> bool {
        let Some((col, value)) = &self.sheet_filter else {
            return true;
        };
        item[1].as_str().is_some_and(|s| s.starts_with("Row 1:"))
            || row(item).is_none_or(|r| r.get(*col) == Some(value))
    }

    fn sheet_rows(&self) -> Vec<Vec<String>> {
        self.items.iter().filter_map(row).collect()
    }

    fn set_rows(&mut self, data: Vec<Vec<String>>) {
        self.items.retain(|i| row(i).is_none());
        for (i, cells) in data.iter().enumerate() {
            self.items.push(json!([
                "text",
                format!("Row {}: {}", i + 1, cells.join(" | "))
            ]));
        }
    }

    pub(super) fn sheet_press(&mut self, name: &str) -> bool {
        let mut data = self.sheet_rows();
        if data.len() < 2 {
            return false;
        }
        let header = &data[0];
        let col = |s: &str| header.iter().position(|v| v == s);
        match name {
            "Protect range" => {
                if !self.items.iter().any(|i| i[1] == "Range to protect") {
                    self.items.extend([
                        json!(["field", "Range to protect", self.value("Name box")]),
                        json!(["button", "Set permissions"]),
                        json!(["button", "Cancel"]),
                    ]);
                }
            }
            "Set permissions" => {
                self.items.push(json!(["button", "Only you"]));
                self.items.push(json!(["button", "Show warning"]));
            }
            "Only you" | "Show warning" | "Cancel"
                if self.items.iter().any(|i| i[1] == "Range to protect") =>
            {
                if name != "Cancel" {
                    let range = self.value("Range to protect").to_string();
                    if range
                        .split(',')
                        .flat_map(|s| s.trim().split(':'))
                        .any(|s| address(s).is_none())
                    {
                        self.items.push(json!(["text", "Invalid range"]));
                        return true;
                    }
                    self.items.push(json!([
                        "text",
                        format!("Protected ranges · {range} · {name}")
                    ]));
                }
                self.items.retain(|i| {
                    !matches!(
                        i[1].as_str(),
                        Some(
                            "Range to protect"
                                | "Set permissions"
                                | "Only you"
                                | "Show warning"
                                | "Cancel"
                        )
                    )
                });
                self.focus = None;
            }
            "Sort" => {
                for label in header {
                    for order in ["A to Z", "Z to A"] {
                        let option = format!("Sort {label} {order}");
                        if !self.items.iter().any(|i| i[1] == option) {
                            self.items.push(json!(["button", option]));
                        }
                    }
                }
            }
            s if s.starts_with("Sort ") => {
                let Some(label) = s[5..]
                    .strip_suffix(" A to Z")
                    .or_else(|| s[5..].strip_suffix(" Z to A"))
                else {
                    return false;
                };
                let Some(index) = col(label) else {
                    return false;
                };
                data[1..].sort_by(|a, b| {
                    let a = a.get(index).map(String::as_str).unwrap_or_default();
                    let b = b.get(index).map(String::as_str).unwrap_or_default();
                    let cmp = match (a.parse::<f64>(), b.parse::<f64>()) {
                        (Ok(x), Ok(y)) => x.total_cmp(&y),
                        _ => a.cmp(b),
                    };
                    if s.ends_with("Z to A") {
                        cmp.reverse()
                    } else {
                        cmp
                    }
                });
                self.items.retain(|i| {
                    i[0] != "button" || !i[1].as_str().is_some_and(|s| s.starts_with("Sort "))
                });
                self.set_rows(data);
            }
            "Split text to columns" => {
                self.items.push(json!(["button", "Space"]));
                self.items.push(json!(["button", "Comma"]));
                self.items.push(json!([
                    "text",
                    "New columns will be inserted to the right."
                ]));
            }
            "Space" | "Comma" => {
                let Some((_, index)) = address(self.value("Name box")) else {
                    return false;
                };
                let sep = if name == "Space" { ' ' } else { ',' };
                let width = data
                    .iter()
                    .filter_map(|r| r.get(index))
                    .map(|s| s.split(sep).count())
                    .max()
                    .unwrap_or(1);
                for r in &mut data {
                    if r.len() <= index {
                        r.resize(index + 1, String::new());
                    }
                    let mut parts: Vec<_> =
                        r[index].split(sep).map(|s| s.trim().to_owned()).collect();
                    parts.resize(width, String::new());
                    r.splice(index..=index, parts);
                }
                if let Some((i, _)) = self.sheet_filter.as_mut() {
                    if *i > index {
                        *i += width - 1;
                    }
                }
                self.set_rows(data);
                self.items.retain(|i| {
                    !matches!(
                        i[1].as_str(),
                        Some("Space" | "Comma" | "New columns will be inserted to the right.")
                    )
                });
            }
            "active" | "inactive" => {
                let Some(index) = col("Status") else {
                    return false;
                };
                self.sheet_filter = Some((index, name.to_string()));
                self.items.retain(|i| {
                    !i[1]
                        .as_str()
                        .is_some_and(|s| s.starts_with("Filter applied:"))
                });
                self.items
                    .push(json!(["text", format!("Filter applied: Status = {name}")]));
                self.swap("Filter", "Remove filter");
            }
            "Remove filter" | "Clear" => {
                self.sheet_filter = None;
                self.items.retain(|i| {
                    !i[1]
                        .as_str()
                        .is_some_and(|s| s.starts_with("Filter applied:"))
                });
                self.swap("Remove filter", "Filter");
            }
            "Remove duplicates" => {
                self.items
                    .push(json!(["heading", "Compare values in column"]));
                for label in header {
                    self.items
                        .push(json!(["button", format!("Compare {label}")]));
                }
            }
            s if s.starts_with("Compare ") => {
                let Some(index) = col(&s[8..]) else {
                    return false;
                };
                let mut unique = HashSet::new();
                let before = data.len();
                let mut header = true;
                data.retain(|r| {
                    if std::mem::take(&mut header)
                        || self
                            .sheet_filter
                            .as_ref()
                            .is_some_and(|(c, v)| r.get(*c) != Some(v))
                    {
                        return true;
                    }
                    r.get(index)
                        .is_none_or(|v| v.is_empty() || unique.insert(v.clone()))
                });
                self.items.push(json!([
                    "text",
                    format!("{} duplicate rows removed", before - data.len())
                ]));
                self.set_rows(data);
            }
            "Conditional formatting" => {
                self.items.extend([
                    json!(["button", "Less than"]),
                    json!(["field", "Threshold", ""]),
                    json!(["button", "Red fill"]),
                    json!(["button", "Done"]),
                ]);
            }
            "Less than" | "Red fill" => self.swap(name, &format!("{name} (selected)")),
            "Done" if self.items.iter().any(|i| i[1] == "Less than (selected)") => {
                let Ok(limit) = self.value("Threshold").parse::<f64>() else {
                    return false;
                };
                let matches: Vec<_> = data
                    .iter()
                    .flatten()
                    .filter(|s| s.parse::<f64>().is_ok_and(|v| v < limit))
                    .collect();
                self.items.push(json!([
                    "text",
                    format!("Conditional formatting: highlighted values {matches:?}")
                ]));
                self.items.retain(|i| i[1] != "Threshold" && i[1] != "Done");
            }
            "Line chart" | "Pie chart" | "Bar chart" => {
                let Some(index) = col("Amount") else {
                    return false;
                };
                let points: Vec<_> = data
                    .iter()
                    .skip(1)
                    .filter_map(|r| Some((r.first()?, r.get(index)?.parse::<i64>().ok()?)))
                    .collect();
                if points.is_empty() {
                    return false;
                }
                self.items
                    .push(json!(["image", format!("{name} of Amount: {points:?}")]));
            }
            "Comma separated values (.csv)" => {
                let data: Vec<_> = self
                    .items
                    .iter()
                    .filter(|i| self.visible_row(i))
                    .filter_map(row)
                    .collect();
                let csv = data
                    .iter()
                    .map(|r| {
                        r.iter()
                            .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                self.downloads.insert("Sales.csv".to_owned(), csv);
                self.items.push(json!([
                    "text",
                    format!("Downloaded Sales.csv · {} rows", data.len())
                ]));
            }
            _ => return false,
        }
        true
    }

    pub(super) fn sheet_enter(&mut self) -> bool {
        if self.focus.as_deref() != Some("Name box") {
            return false;
        }
        let cell = self.value("Name box").to_string();
        let Some((r, c)) = address(&cell) else {
            return false;
        };
        let selected = self
            .sheet_rows()
            .get(r)
            .and_then(|row| row.get(c))
            .cloned()
            .unwrap_or_default();
        self.items.retain(|i| i[0] != "cell");
        self.items
            .push(json!(["cell", format!("{cell} selected: {selected}")]));
        self.focus = Some("Grid".into());
        true
    }

    pub(super) fn sheet_type(&mut self, text: &str) {
        let Some((r, c)) = address(self.value("Name box")) else {
            return;
        };
        let mut data = self.sheet_rows();
        for (i, line) in text.lines().enumerate() {
            if r + i >= 1000 {
                break;
            }
            if data.len() <= r + i {
                data.resize_with(r + i + 1, Vec::new);
            }
            let row = &mut data[r + i];
            for (j, value) in line.split('\t').take(26 - c).enumerate() {
                if row.len() <= c + j {
                    row.resize(c + j + 1, String::new());
                }
                row[c + j] = value.to_owned();
            }
        }
        self.set_rows(data);
    }
}
