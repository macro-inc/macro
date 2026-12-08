//! Reading and patching single cells of a chart's embedded workbook.
//!
//! PowerPoint treats the workbook as the chart's data: the caches in the
//! chart part are a copy of the cells its formulas (`c:f`) name. Data edits
//! therefore change only the cells whose values changed, keeping every other
//! cell (formulas, totals, rich text, styles) byte for byte, and the caches
//! are read back from the cells.

use super::chart::xml_text;
use super::chart_data::{column_name, number_text};
use crate::chart::numfmt;
use crate::error::{Error, Result};
use crate::opc::Package;
use crate::xml::{NodeId, Ns, XmlDoc};
use nom::branch::alt;
use nom::bytes::complete::{tag, take_while_m_n, take_while1};
use nom::character::complete::{char, digit1};
use nom::combinator::{all_consuming, map, map_res, opt, value};
use nom::multi::many0;
use nom::sequence::{delimited, preceded};
use nom::{IResult, Parser};
use std::collections::HashMap;

/// Last column a worksheet has (`XFD`, 0-based).
const MAX_COLUMN: u32 = 16_383;
/// Last row a worksheet has.
const MAX_ROW: u32 = 1_048_576;

/// A cell position: 0-based column, 1-based row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct CellRef {
    pub col: u32,
    pub row: u32,
}

impl CellRef {
    pub(crate) fn new(col: u32, row: u32) -> Option<Self> {
        (col <= MAX_COLUMN && (1..=MAX_ROW).contains(&row)).then_some(Self { col, row })
    }

    /// `B2`.
    pub(crate) fn a1(self) -> String {
        format!("{}{}", column_name(self.col as usize), self.row)
    }

    /// `$B$2`.
    pub(crate) fn absolute(self) -> String {
        format!("${}${}", column_name(self.col as usize), self.row)
    }
}

/// A rectangular reference on one sheet, as a chart formula writes it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SheetRange {
    /// The sheet as the formula writes it (quoted when needed).
    pub sheet_written: String,
    /// The sheet name, unquoted.
    pub sheet: String,
    pub start: CellRef,
    pub end: CellRef,
}

impl SheetRange {
    /// The cells of a one-row or one-column range, in order; `None` for a
    /// block spanning both.
    pub(crate) fn line(&self) -> Option<Vec<CellRef>> {
        let (a, b) = (self.start, self.end);
        if a.row == b.row {
            Some(
                (a.col..=b.col)
                    .map(|col| CellRef { col, row: a.row })
                    .collect(),
            )
        } else if a.col == b.col {
            Some(
                (a.row..=b.row)
                    .map(|row| CellRef { col: a.col, row })
                    .collect(),
            )
        } else {
            None
        }
    }
}

/// The formula text of `cells` (a contiguous line) on `sheet_written`.
pub(crate) fn formula(sheet_written: &str, cells: &[CellRef]) -> Option<String> {
    let (first, last) = (cells.first()?, cells.last()?);
    Some(if first == last {
        format!("{sheet_written}!{}", first.absolute())
    } else {
        format!("{sheet_written}!{}:{}", first.absolute(), last.absolute())
    })
}

fn column_letters(input: &str) -> IResult<&str, u32> {
    map_res(
        take_while_m_n(1, 3, |c: char| c.is_ascii_alphabetic()),
        |letters: &str| {
            let n = letters.chars().fold(0u32, |acc, c| {
                acc * 26 + u32::from(c.to_ascii_uppercase() as u8 - b'A' + 1)
            });
            if (1..=MAX_COLUMN + 1).contains(&n) {
                Ok(n - 1)
            } else {
                Err(())
            }
        },
    )
    .parse(input)
}

fn cell(input: &str) -> IResult<&str, CellRef> {
    map_res(
        (
            opt(char('$')),
            column_letters,
            opt(char('$')),
            map_res(digit1, str::parse::<u32>),
        ),
        |(_, col, _, row)| CellRef::new(col, row).ok_or(()),
    )
    .parse(input)
}

/// A quoted sheet name: `'It''s'` → `It's`.
fn quoted_sheet(input: &str) -> IResult<&str, String> {
    delimited(
        char('\''),
        many0(alt((
            value("'", tag("''")),
            take_while1(|c: char| c != '\''),
        ))),
        char('\''),
    )
    .map(|parts: Vec<&str>| parts.concat())
    .parse(input)
}

fn plain_sheet(input: &str) -> IResult<&str, String> {
    map(
        take_while1(|c: char| !matches!(c, '!' | '\'' | '[' | ']' | '(' | ')' | ',' | ' ' | ':')),
        str::to_owned,
    )
    .parse(input)
}

fn range(input: &str) -> IResult<&str, SheetRange> {
    let start = input;
    let (rest, sheet) = alt((quoted_sheet, plain_sheet)).parse(input)?;
    let sheet_written = start[..start.len() - rest.len()].to_owned();
    let (rest, (a, b)) = preceded(char('!'), (cell, opt(preceded(char(':'), cell)))).parse(rest)?;
    let b = b.unwrap_or(a);
    let range = SheetRange {
        sheet_written,
        sheet,
        start: CellRef {
            col: a.col.min(b.col),
            row: a.row.min(b.row),
        },
        end: CellRef {
            col: a.col.max(b.col),
            row: a.row.max(b.row),
        },
    };
    Ok((rest, range))
}

/// Parses a range without a sheet (`B2`, `B1:L1`), corners normalized.
pub(crate) fn parse_cells(a1: &str) -> Option<(CellRef, CellRef)> {
    let (_, (a, b)) = all_consuming((cell, opt(preceded(char(':'), cell))))
        .parse(a1.trim())
        .ok()?;
    let b = b.unwrap_or(a);
    Some((
        CellRef {
            col: a.col.min(b.col),
            row: a.row.min(b.row),
        },
        CellRef {
            col: a.col.max(b.col),
            row: a.row.max(b.row),
        },
    ))
}

/// Parses a chart formula naming one range on one sheet
/// (`'Sheet 1'!$B$2:$L$2`); unions, external books, and names are `None`.
pub(crate) fn parse_range(formula: &str) -> Option<SheetRange> {
    all_consuming(range)
        .parse(formula.trim())
        .ok()
        .map(|(_, r)| r)
}

/// What a cell holds, as its cached value says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CellValue {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

/// Excel's built-in number formats a style can name by id.
fn builtin_format(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yyyy h:mm",
        37 => "#,##0 ;(#,##0)",
        38 => "#,##0 ;[Red](#,##0)",
        39 => "#,##0.00;(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        41 => r#"_(* #,##0_);_(* \(#,##0\);_(* "-"_);_(@_)"#,
        42 => r#"_("$"* #,##0_);_("$"* \(#,##0\);_("$"* "-"_);_(@_)"#,
        43 => r#"_(* #,##0.00_);_(* \(#,##0.00\);_(* "-"??_);_(@_)"#,
        44 => r#"_("$"* #,##0.00_);_("$"* \(#,##0.00\);_("$"* "-"??_);_(@_)"#,
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

/// Element children of `node` named `local` (any namespace).
fn kids<'a>(doc: &'a XmlDoc, node: NodeId, local: &'a str) -> impl Iterator<Item = NodeId> + 'a {
    doc.children(node).filter(move |&c| doc.local(c) == local)
}

fn kid(doc: &XmlDoc, node: NodeId, local: &str) -> Option<NodeId> {
    kids(doc, node, local).next()
}

/// The plain text of a string item (`si` or `is`): its `t`, or its runs' `t`s.
fn string_item(doc: &XmlDoc, item: NodeId) -> String {
    if let Some(t) = kid(doc, item, "t") {
        return doc.text(t);
    }
    kids(doc, item, "r")
        .filter_map(|r| kid(doc, r, "t"))
        .map(|t| doc.text(t))
        .collect()
}

/// Parses a fragment in the document's main namespace and imports it.
fn import_main(doc: &mut XmlDoc, xml: &str) -> Result<NodeId> {
    const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let ns = doc.ns_uri(doc.ns(doc.root())).unwrap_or(MAIN_NS).to_owned();
    let wrapped = format!("<w xmlns=\"{ns}\">{xml}</w>");
    let frag = XmlDoc::parse(wrapped.as_bytes(), "worksheet fragment")?;
    let first = frag
        .first_child(frag.root())
        .ok_or_else(|| Error::InvalidEdit("empty worksheet fragment".into()))?;
    Ok(doc.import(&frag, first))
}

/// One worksheet of an embedded workbook, opened for reading and patching.
pub(crate) struct Sheet {
    pkg: Package,
    book: String,
    part: String,
    doc: XmlDoc,
    shared: Vec<String>,
    /// Number format code of each cell style (`cellXfs` index).
    formats: Vec<Option<String>>,
    rows: HashMap<u32, NodeId>,
    cells: HashMap<CellRef, NodeId>,
    /// Tables on the sheet: part name, document, and whether a write changed it.
    tables: Vec<(String, XmlDoc, bool)>,
    /// Whether a write replaced a formula (the calculation chain then lists a
    /// cell that has none).
    replaced_formula: bool,
    wrote: bool,
}

impl Sheet {
    /// Opens sheet `name` (matched ignoring case) of a workbook.
    pub(crate) fn open(bytes: &[u8], name: &str) -> Result<Self> {
        let pkg = Package::open(bytes.to_vec())?;
        let book = pkg.main_part()?;
        let book_doc = XmlDoc::parse(&pkg.read(&book)?, &book)?;
        let sheet_node = kid(&book_doc, book_doc.root(), "sheets")
            .and_then(|sheets| {
                kids(&book_doc, sheets, "sheet").find(|&s| {
                    book_doc
                        .attr(s, "name")
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
            })
            .ok_or_else(|| Error::MissingPart(format!("sheet `{name}` of the chart's workbook")))?;
        let rid = book_doc
            .attr_ns(sheet_node, Ns::R, "id")
            .ok_or_else(|| Error::MissingPart(format!("sheet `{name}` has no relationship")))?;
        let book_rels = pkg.rels(&book)?;
        let part = book_rels
            .target_part(rid)
            .filter(|p| pkg.has_part(p))
            .ok_or_else(|| Error::MissingPart(format!("worksheet {rid}")))?;
        let doc = XmlDoc::parse(&pkg.read(&part)?, &part)?;
        let related = |suffix: &str| {
            book_rels
                .iter()
                .find(|r| r.rel_type.ends_with(suffix))
                .map(|r| crate::opc::resolve_target(&book, &r.target))
                .filter(|p| pkg.has_part(p))
        };
        let shared = match related("/sharedStrings") {
            Some(p) => {
                let sst = XmlDoc::parse(&pkg.read(&p)?, &p)?;
                kids(&sst, sst.root(), "si")
                    .map(|si| string_item(&sst, si))
                    .collect()
            }
            None => Vec::new(),
        };
        let formats = match related("/styles") {
            Some(p) => {
                let styles = XmlDoc::parse(&pkg.read(&p)?, &p)?;
                let custom: HashMap<u32, String> = kid(&styles, styles.root(), "numFmts")
                    .map(|n| {
                        kids(&styles, n, "numFmt")
                            .filter_map(|f| {
                                let id = styles.attr(f, "numFmtId")?.parse().ok()?;
                                Some((id, styles.attr(f, "formatCode")?.to_owned()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                kid(&styles, styles.root(), "cellXfs")
                    .map(|xfs| {
                        kids(&styles, xfs, "xf")
                            .map(|xf| {
                                let id: u32 = styles
                                    .attr(xf, "numFmtId")
                                    .and_then(|i| i.parse().ok())
                                    .unwrap_or(0);
                                custom
                                    .get(&id)
                                    .cloned()
                                    .or_else(|| builtin_format(id).map(str::to_owned))
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
            None => Vec::new(),
        };
        let mut tables = Vec::new();
        for r in pkg.rels(&part)?.iter() {
            if !r.rel_type.ends_with("/table") {
                continue;
            }
            let target = crate::opc::resolve_target(&part, &r.target);
            if pkg.has_part(&target) {
                let t = XmlDoc::parse(&pkg.read(&target)?, &target)?;
                tables.push((target, t, false));
            }
        }
        let mut sheet = Self {
            pkg,
            book,
            part,
            doc,
            shared,
            formats,
            rows: HashMap::new(),
            cells: HashMap::new(),
            tables,
            replaced_formula: false,
            wrote: false,
        };
        sheet.index()?;
        Ok(sheet)
    }

    fn sheet_data(&self) -> Result<NodeId> {
        kid(&self.doc, self.doc.root(), "sheetData")
            .ok_or_else(|| Error::InvalidEdit("the worksheet has no sheetData".into()))
    }

    /// Indexes rows and cells by position. Rows and cells without `r` follow
    /// the one before them, as Excel reads them.
    fn index(&mut self) -> Result<()> {
        let data = self.sheet_data()?;
        let mut last_row = 0;
        let rows: Vec<NodeId> = kids(&self.doc, data, "row").collect();
        for row in rows {
            let r = self
                .doc
                .attr(row, "r")
                .and_then(|r| r.parse().ok())
                .unwrap_or(last_row + 1);
            last_row = r;
            self.rows.insert(r, row);
            let mut next_col = 0;
            let cells: Vec<NodeId> = kids(&self.doc, row, "c").collect();
            for c in cells {
                let pos = self
                    .doc
                    .attr(c, "r")
                    .and_then(|a| cell(a).ok())
                    .filter(|(rest, _)| rest.is_empty())
                    .map(|(_, p)| p)
                    .or_else(|| CellRef::new(next_col, r));
                if let Some(pos) = pos {
                    next_col = pos.col + 1;
                    self.cells.insert(pos, c);
                }
            }
        }
        Ok(())
    }

    /// The cached value of a cell.
    pub(crate) fn value(&self, at: CellRef) -> CellValue {
        let Some(&c) = self.cells.get(&at) else {
            return CellValue::Empty;
        };
        let doc = &self.doc;
        let v = kid(doc, c, "v").map(|v| doc.text(v));
        match doc.attr(c, "t").unwrap_or("n") {
            "s" => v
                .and_then(|i| i.trim().parse::<usize>().ok())
                .and_then(|i| self.shared.get(i).cloned())
                .map_or(CellValue::Empty, CellValue::Text),
            "inlineStr" => kid(doc, c, "is")
                .map(|is| CellValue::Text(string_item(doc, is)))
                .unwrap_or(CellValue::Empty),
            "str" => v.map_or(CellValue::Empty, CellValue::Text),
            "b" => v.map_or(CellValue::Empty, |b| CellValue::Bool(b.trim() == "1")),
            "e" => v.map_or(CellValue::Empty, CellValue::Error),
            _ => v
                .and_then(|n| n.trim().parse::<f64>().ok())
                .filter(|n| n.is_finite())
                .map_or(CellValue::Empty, CellValue::Number),
        }
    }

    /// Whether a cell holds anything: a value, a formula (with or without a
    /// cached result) or inline text. Absent and styled blank cells are free.
    pub(crate) fn occupied(&self, at: CellRef) -> bool {
        self.cells
            .get(&at)
            .is_some_and(|&c| self.doc.children(c).next().is_some())
    }

    /// Gives every cell and row of `row`'s neighbourhood its explicit
    /// address, so inserting or removing one never moves cells whose
    /// address was implied by their position.
    fn pin_addresses(&mut self, row: u32) {
        let rows: Vec<(u32, NodeId)> = self.rows.iter().map(|(&r, &n)| (r, n)).collect();
        for (r, node) in rows {
            if self.doc.attr(node, "r").is_none() {
                self.doc.set_attr(node, "r", &r.to_string());
            }
        }
        let cells: Vec<(CellRef, NodeId)> = self
            .cells
            .iter()
            .filter(|(p, _)| p.row == row)
            .map(|(&p, &n)| (p, n))
            .collect();
        for (at, node) in cells {
            if self.doc.attr(node, "r").is_none() {
                self.doc.set_attr(node, "r", &at.a1());
            }
        }
    }

    /// The number format code of a cell's style.
    pub(crate) fn format(&self, at: CellRef) -> Option<&str> {
        let &c = self.cells.get(&at)?;
        let s: usize = self.doc.attr(c, "s")?.parse().ok()?;
        self.formats.get(s)?.as_deref()
    }

    /// The text a cell shows: text as is, numbers in their format.
    pub(crate) fn display(&self, at: CellRef) -> Option<String> {
        match self.value(at) {
            CellValue::Empty => None,
            CellValue::Text(t) | CellValue::Error(t) => Some(t),
            CellValue::Bool(b) => Some(if b { "TRUE" } else { "FALSE" }.into()),
            CellValue::Number(n) => Some(match self.format(at) {
                Some(code) if code != "General" => numfmt::format(n, code, false),
                _ => numfmt::general(n),
            }),
        }
    }

    /// The row element at `row`, created in order when missing.
    fn row_node(&mut self, row: u32) -> Result<NodeId> {
        if let Some(&n) = self.rows.get(&row) {
            return Ok(n);
        }
        self.pin_addresses(row);
        let data = self.sheet_data()?;
        let node = import_main(&mut self.doc, &format!("<row r=\"{row}\"/>"))?;
        let after = self.rows.keys().copied().filter(|&r| r > row).min();
        match after.and_then(|r| self.rows.get(&r).copied()) {
            Some(next) => self.doc.insert_before(next, node),
            None => self.doc.append_child(data, node),
        }
        self.rows.insert(row, node);
        Ok(node)
    }

    /// Replaces a cell's content with `content_xml` (children and type),
    /// keeping its style; creates the cell in order when missing.
    fn put(&mut self, at: CellRef, kind: Option<&str>, content_xml: &str) -> Result<()> {
        self.keep_shared_master(at)?;
        self.put_unchecked(at, kind, content_xml)
    }

    /// [`Self::put`] without the shared-formula check: for a write that keeps
    /// the cell's shared formula.
    fn put_unchecked(&mut self, at: CellRef, kind: Option<&str>, content_xml: &str) -> Result<()> {
        self.wrote = true;
        self.pin_addresses(at.row);
        let style = self
            .cells
            .get(&at)
            .and_then(|&c| self.doc.attr(c, "s").map(str::to_owned));
        if let Some(&old) = self.cells.get(&at) {
            self.replaced_formula |= kid(&self.doc, old, "f").is_some();
        }
        let s = style.map_or_else(String::new, |s| format!(" s=\"{}\"", xml_text(&s)));
        let t = kind.map_or_else(String::new, |t| format!(" t=\"{t}\""));
        let node = import_main(
            &mut self.doc,
            &format!("<c r=\"{}\"{s}{t}>{content_xml}</c>", at.a1()),
        )?;
        match self.cells.get(&at).copied() {
            Some(old) => {
                self.doc.insert_before(old, node);
                self.doc.detach(old);
            }
            None => {
                let row = self.row_node(at.row)?;
                let next = self
                    .cells
                    .iter()
                    .filter(|(p, _)| p.row == at.row && p.col > at.col)
                    .min_by_key(|(p, _)| p.col)
                    .map(|(_, &n)| n);
                match next {
                    Some(n) => self.doc.insert_before(n, node),
                    None => self.doc.append_child(row, node),
                }
            }
        }
        self.cells.insert(at, node);
        Ok(())
    }

    /// Empties a cell: a styled one keeps its style, others go.
    fn clear(&mut self, at: CellRef) -> Result<()> {
        let Some(&c) = self.cells.get(&at) else {
            return Ok(());
        };
        self.keep_shared_master(at)?;
        if self.doc.attr(c, "s").is_some() {
            return self.put(at, None, "");
        }
        self.wrote = true;
        self.pin_addresses(at.row);
        self.replaced_formula |= kid(&self.doc, c, "f").is_some();
        self.doc.detach(c);
        self.cells.remove(&at);
        Ok(())
    }

    /// The range, group, and expression of the shared formula `at` is the
    /// master of.
    fn shared_master(&self, at: CellRef) -> Option<(String, String, String)> {
        let f = self.cells.get(&at).and_then(|&c| kid(&self.doc, c, "f"))?;
        let doc = &self.doc;
        if doc.attr(f, "t") != Some("shared") {
            return None;
        }
        Some((
            doc.attr(f, "ref")?.to_owned(),
            doc.attr(f, "si")?.to_owned(),
            doc.text(f),
        ))
    }

    /// Refuses to overwrite the master of a shared formula other cells use:
    /// they hold only a reference to its expression, which would go with it.
    fn keep_shared_master(&self, at: CellRef) -> Result<()> {
        let Some(f) = self.cells.get(&at).and_then(|&c| kid(&self.doc, c, "f")) else {
            return Ok(());
        };
        let doc = &self.doc;
        if doc.attr(f, "t") != Some("shared") || doc.attr(f, "ref").is_none() {
            return Ok(());
        }
        let Some(si) = doc.attr(f, "si") else {
            return Ok(());
        };
        let followed = self.cells.iter().any(|(&p, &c)| {
            p != at
                && kid(doc, c, "f").is_some_and(|g| {
                    doc.attr(g, "t") == Some("shared") && doc.attr(g, "si") == Some(si)
                })
        });
        if followed {
            return Err(Error::InvalidEdit(format!(
                "{} holds a formula other cells share, so it can't be changed here; edit it in the workbook",
                at.a1()
            )));
        }
        Ok(())
    }

    /// Writes a number, or empties the cell for `None`.
    pub(crate) fn set_number(&mut self, at: CellRef, value: Option<f64>) -> Result<()> {
        match value {
            Some(v) => self.put(at, None, &format!("<v>{}</v>", number_text(v))),
            None => self.clear(at),
        }
    }

    /// Writes text (an inline string), or empties the cell for `""`.
    pub(crate) fn set_text(&mut self, at: CellRef, text: &str) -> Result<()> {
        if text.is_empty() {
            return self.clear(at);
        }
        let space = if text.trim() != text {
            " xml:space=\"preserve\""
        } else {
            ""
        };
        self.put(
            at,
            Some("inlineStr"),
            &format!("<is><t{space}>{}</t></is>", xml_text(text)),
        )
    }

    /// Moves a table that held the chart's data (`old`, a block) to hold its
    /// new data (`new`): its range, filter and columns follow, and header
    /// cells get the unique, non-empty names a table needs (written back,
    /// so the chart reads the same names).
    pub(crate) fn fit_tables(
        &mut self,
        old: (CellRef, CellRef),
        new: (CellRef, CellRef),
    ) -> Result<()> {
        for i in 0..self.tables.len() {
            let doc = &self.tables[i].1;
            let root = doc.root();
            let Some(range) = doc
                .attr(root, "ref")
                .and_then(|r| parse_range(&format!("S!{r}")))
            else {
                continue;
            };
            let covers = range.start.col <= old.0.col
                && range.start.row <= old.0.row
                && range.end.col >= old.1.col
                && range.end.row >= old.1.row;
            if !covers {
                continue;
            }
            // Only the table's edges that were the data's edges follow it;
            // the rest of the table (other columns, rows below) stays.
            let edge = |table: u32, was: u32, now: u32| if table == was { now } else { table };
            let start = CellRef {
                col: edge(range.start.col, old.0.col, new.0.col),
                row: edge(range.start.row, old.0.row, new.0.row),
            };
            let end = CellRef {
                col: edge(range.end.col, old.1.col, new.1.col),
                row: edge(range.end.row, old.1.row, new.1.row),
            };
            if (start, end) == (range.start, range.end)
                || start.col > end.col
                || start.row > end.row
            {
                continue;
            }
            let header_row = start.row;
            // A table without a header row has data there: the names go in
            // its columns only.
            let has_header = self.tables[i].1.attr(root, "headerRowCount") != Some("0");
            let mut used: Vec<String> = Vec::new();
            let mut names = Vec::new();
            for (n, col) in (start.col..=end.col).enumerate() {
                let at = CellRef {
                    col,
                    row: header_row,
                };
                let text = self.display(at).unwrap_or_default().trim().to_owned();
                let base = match (text.is_empty(), n) {
                    (false, _) => text.clone(),
                    (true, 0) => "Category".to_owned(),
                    (true, _) => format!("Series{n}"),
                };
                let mut unique = base.clone();
                let mut k = 2;
                while used.iter().any(|u| u.eq_ignore_ascii_case(&unique)) {
                    unique = format!("{base}{k}");
                    k += 1;
                }
                used.push(unique.clone());
                if has_header && unique != text {
                    self.set_text(at, &unique)?;
                }
                names.push(unique);
            }
            let range_text = format!("{}:{}", start.a1(), end.a1());
            let (_, doc, changed) = &mut self.tables[i];
            let root = doc.root();
            doc.set_attr(root, "ref", &range_text);
            if let Some(filter) = kid(doc, root, "autoFilter") {
                doc.set_attr(filter, "ref", &range_text);
            }
            // Columns keep their definitions (formulas, totals) by position;
            // only names change, and the count follows the range.
            let holder = kid(doc, root, "tableColumns")
                .ok_or_else(|| Error::InvalidEdit("the table has no columns".into()))?;
            let old_columns: Vec<NodeId> = kids(doc, holder, "tableColumn").collect();
            let mut next_id = old_columns
                .iter()
                .filter_map(|&c| doc.attr_i64(c, "id"))
                .max()
                .unwrap_or(0);
            for (n, name) in names.iter().enumerate() {
                match old_columns.get(n) {
                    Some(&column) => doc.set_attr(column, "name", name),
                    None => {
                        next_id += 1;
                        let column = import_main(
                            doc,
                            &format!(
                                "<tableColumn id=\"{next_id}\" name=\"{}\"/>",
                                xml_text(name)
                            ),
                        )?;
                        doc.append_child(holder, column);
                    }
                }
            }
            for &extra in old_columns.iter().skip(names.len()) {
                doc.detach(extra);
            }
            doc.set_attr(holder, "count", &names.len().to_string());
            *changed = true;
            self.wrote = true;
        }
        Ok(())
    }

    /// Writes a formula with its calculated result.
    pub(crate) fn set_formula(
        &mut self,
        at: CellRef,
        formula: &str,
        result: &CellValue,
    ) -> Result<()> {
        let text = formula.trim_start_matches('=');
        // The master of a shared formula keeps it when only its result
        // changed: the cells that share it read its expression.
        let shared = self
            .shared_master(at)
            .filter(|(_, _, master)| master == text);
        let f = match &shared {
            Some((range, si, _)) => format!(
                "<f t=\"shared\" ref=\"{}\" si=\"{}\">{}</f>",
                xml_text(range),
                xml_text(si),
                xml_text(text)
            ),
            None => format!("<f>{}</f>", xml_text(text)),
        };
        let (kind, content) = match result {
            CellValue::Empty => (None, f),
            CellValue::Number(v) => (None, format!("{f}<v>{}</v>", number_text(*v))),
            CellValue::Text(t) => (Some("str"), format!("{f}<v>{}</v>", xml_text(t))),
            CellValue::Bool(b) => (Some("b"), format!("{f}<v>{}</v>", if *b { 1 } else { 0 })),
            CellValue::Error(e) => (Some("e"), format!("{f}<v>{}</v>", xml_text(e))),
        };
        if shared.is_some() {
            self.put_unchecked(at, kind, &content)
        } else {
            self.put(at, kind, &content)
        }
    }

    /// Whether any cell of the sheet has a formula.
    fn has_formulas(&self) -> bool {
        self.cells
            .values()
            .any(|&c| kid(&self.doc, c, "f").is_some())
    }

    /// The workbook's bytes with the patched sheet; unchanged parts keep
    /// their bytes, and an untouched workbook comes back as it was read.
    pub(crate) fn save(mut self) -> Result<Vec<u8>> {
        if !self.wrote {
            return self.pkg.save();
        }
        if let Some(dim) = kid(&self.doc, self.doc.root(), "dimension") {
            let cols = self.cells.keys().map(|p| p.col);
            let rows = self.cells.keys().map(|p| p.row);
            if let (Some(c0), Some(c1), Some(r0), Some(r1)) = (
                cols.clone().min(),
                cols.max(),
                rows.clone().min(),
                rows.max(),
            ) {
                let start = CellRef { col: c0, row: r0 }.a1();
                let end = CellRef { col: c1, row: r1 }.a1();
                self.doc.set_attr(dim, "ref", &format!("{start}:{end}"));
            }
        }
        let formulas = self.has_formulas();
        self.pkg.write(&self.part, self.doc.to_bytes(), None);
        for (part, doc, changed) in &self.tables {
            if *changed {
                self.pkg.write(part, doc.to_bytes(), None);
            }
        }
        if self.replaced_formula {
            drop_calc_chain(&mut self.pkg, &self.book)?;
        }
        if formulas {
            // Formulas reading a changed cell hold stale results: Excel
            // recalculates them when the workbook opens.
            let mut book = XmlDoc::parse(&self.pkg.read(&self.book)?, &self.book)?;
            let root = book.root();
            let calc = match kid(&book, root, "calcPr") {
                Some(c) => c,
                None => {
                    let c = import_main(&mut book, "<calcPr/>")?;
                    book.insert_in_order(root, c, WORKBOOK_ORDER);
                    c
                }
            };
            book.set_attr(calc, "fullCalcOnLoad", "1");
            self.pkg.write(&self.book, book.to_bytes(), None);
        }
        self.pkg.save()
    }
}

/// Child order of `workbook` (CT_Workbook).
const WORKBOOK_ORDER: &[&str] = &[
    "fileVersion",
    "fileSharing",
    "workbookPr",
    "workbookProtection",
    "bookViews",
    "sheets",
    "functionGroups",
    "externalReferences",
    "definedNames",
    "calcPr",
    "oleSize",
    "customWorkbookViews",
    "pivotCaches",
    "smartTagPr",
    "smartTagTypes",
    "webPublishing",
    "fileRecoveryPr",
    "webPublishObjects",
    "extLst",
];

/// Removes the calculation chain, which lists formula cells a write replaced
/// (Excel rebuilds it).
pub(crate) fn drop_calc_chain(pkg: &mut Package, book: &str) -> Result<()> {
    let mut rels = pkg.rels(book)?;
    let chains: Vec<(String, String)> = rels
        .iter()
        .filter(|r| r.rel_type.ends_with("/calcChain"))
        .map(|r| (r.id.clone(), rels.resolve(r)))
        .collect();
    if chains.is_empty() {
        return Ok(());
    }
    for (id, target) in chains {
        rels.remove(&id);
        pkg.delete(&target);
    }
    pkg.write_rels(&rels);
    Ok(())
}

#[cfg(test)]
#[path = "chart_sheet_test.rs"]
mod test;
