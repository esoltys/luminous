//! Grammar and parser for advanced-search / smart-playlist query strings,
//! consumed by `collection.rs`'s song search.
//!
//! A query is whitespace-separated tokens (quote with `"`/`'` to include a
//! space in a term). Each token is either a bare full-text term, or a
//! `field:value` filter where `field` is a known song attribute (see the
//! match in `parse_field_filter` for the full alias list, e.g.
//! `plays`/`play_count` both mean `playcount`). `value` may be prefixed with
//! a comparator (`>`, `>=`, `<`, `<=`, `!=`, `=`); if omitted, the default is
//! `=` for numeric fields and a substring `LIKE` match for text fields.
//! A numeric or date value may also be a range, `bpm:120..130`, either end
//! optional (`added:-30d..`); it expands to the two ANDed filters
//! `bpm:>=120 bpm:<=130`, so an inverted range simply matches nothing.
//! `bitrate` and `samplerate` take unit suffixes: `bitrate:>=320k` (the
//! column is kbps, and a bare value of 10000 or more is read as bps),
//! `samplerate:96k` (96000 Hz). `format:flac` matches a container family
//! (see [`FileType::from_token`]) and `lossless:true|false` its lossless-ness.
//! `tempo:` selects a named tempo bucket (`tempo:down-tempo`, `tempo:!=extreme`;
//! see [`crate::playlist::tempo_buckets`]); only `=` and `!=` apply, and songs
//! with no BPM match neither.
//! `genre:` reads through the user's genre aliases (#1995), so `genre:Prog Rock`
//! and `genre:Progressive Rock` select the same songs (see [`FilterValue::Genre`]).
//! Unlike other text fields, `genre:=X` / `genre:!=X` compare whole `;`-separated
//! genres, not the whole column: `genre:=Rock` matches `Rock; Pop`.
//! Unrecognized
//! fields are silently dropped (not an error) rather than falling back to a
//! bare-term match.
//!
//! `added` and `lastplayed` also take calendar dates: an absolute day
//! (`2026-01-31`) or a relative offset back from today (`-30d`; units `d`
//! days, `w` weeks, `m` months, `y` years). Both name a *day* in the local
//! time zone, and the comparators read as a person would say them: `>=` from
//! the start of that day, `>` after the end of it, `<` before it, `<=` up to
//! the end of it, `=` anywhere within it. Relative offsets resolve against
//! the clock when the query is parsed, so `added:>=-30d` always means "the
//! last 30 days". A song with no `lastplayed` counts as older than any date.
//! A bare integer is still an epoch-seconds timestamp, compared as-is.

use jiff::{civil::Date, Span};
use rusqlite::types::{ToSqlOutput, Value as SqlValue};
use rusqlite::ToSql;

use crate::genre_aliases::GenreAliases;
use crate::models::FileType;

/// SQL comparison operator for a field filter. `Contains` always renders as
/// `LIKE` — the caller is responsible for wrapping the value in `%...%`
/// (see `parse_field_filter`), this only emits the SQL keyword.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Eq,
    Neq,
    Gt,
    Gte,
    Lt,
    Lte,
    Contains,
}

impl Op {
    pub fn to_sql(&self) -> &'static str {
        match self {
            Op::Eq => "=",
            Op::Neq => "!=",
            Op::Gt => ">",
            Op::Gte => ">=",
            Op::Lt => "<",
            Op::Lte => "<=",
            Op::Contains => "LIKE",
        }
    }
}

/// A parsed filter's right-hand-side value, already coerced to the SQL type
/// its column expects (see `ToSql` impl below) — `Text` values destined for
/// a `Contains` filter already carry the `%...%` wrapping.
#[derive(Debug, Clone, PartialEq)]
pub enum FilterValue {
    Text(String),
    Int(i64),
    Float(f64),
    /// Epoch seconds `[start, end)` covering one local calendar day, for
    /// `=` / `!=` on a date column. Binds as two parameters, not one — go
    /// through [`FieldFilter::push_clause`] rather than binding the value.
    DayRange {
        start: i64,
        end: i64,
    },
    /// A set of integers for `IN (...)`, e.g. the `filetype` codes of a
    /// format family. Binds one parameter per member; go through
    /// [`FieldFilter::push_clause`].
    IntSet(Vec<i64>),
    /// The spellings a `key:` value stands for (#1943): every standard,
    /// enharmonic, long-form and Camelot way a tag could write the same key,
    /// so `key:8A` and `key:Am` find the same songs. Binds one parameter per
    /// spelling; go through [`FieldFilter::push_clause`].
    KeySet(Vec<String>),
    /// A `genre:` value (#1995). `text` is what the user typed; `spellings`
    /// are the lowercased names that count as it (itself, its canonical genre
    /// and every alias of that), filled in by
    /// [`ParsedQuery::resolve_genre_aliases`] — until then just `text`, i.e.
    /// the unaliased behaviour. Binds one parameter per component pattern, plus
    /// a leading substring pattern for `Contains`; go through
    /// [`FieldFilter::push_clause`].
    Genre {
        text: String,
        spellings: Vec<String>,
    },
    /// A `tempo:` bucket (#2019): the half-open BPM range `[min, max)` of a
    /// named tempo bucket (`max: None` is open-ended). Songs with no BPM
    /// (NULL or 0) are in no bucket, so they match neither `=` nor `!=`.
    /// Binds `min` then `max` when present; go through
    /// [`FieldFilter::push_clause`].
    BpmRange {
        min: f64,
        max: Option<f64>,
    },
}

impl ToSql for FilterValue {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        match self {
            FilterValue::Text(s) => Ok(ToSqlOutput::Owned(SqlValue::Text(s.clone()))),
            FilterValue::Int(i) => Ok(ToSqlOutput::Owned(SqlValue::Integer(*i))),
            FilterValue::Float(f) => Ok(ToSqlOutput::Owned(SqlValue::Real(*f))),
            FilterValue::DayRange { .. }
            | FilterValue::IntSet(_)
            | FilterValue::KeySet(_)
            | FilterValue::BpmRange { .. }
            | FilterValue::Genre { .. } => Err(rusqlite::Error::ToSqlConversionFailure(
                "a multi-parameter value binds through FieldFilter::push_clause".into(),
            )),
        }
    }
}

/// One `field:value` filter, ready to splice into a SQL `WHERE` clause as
/// `{sql_column} {op.to_sql()} ?` with `value` bound as the parameter.
/// `field` is the user-facing alias as typed (kept for round-tripping in
/// smart-playlist rule UIs); `sql_column` is the resolved real column name.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldFilter {
    pub field: String,
    pub sql_column: &'static str,
    pub is_numeric: bool,
    pub op: Op,
    pub value: FilterValue,
}

/// Columns holding epoch-second dates, which take calendar-date values.
fn is_date_column(sql_column: &str) -> bool {
    matches!(sql_column, "lastplayed" | "added")
}

impl FieldFilter {
    /// Appends this filter's value(s) to `params` and returns the `WHERE`
    /// clause referring to them. The one way callers should splice a filter
    /// into a query: how many parameters a filter needs is its own business.
    pub fn push_clause(self, params: &mut Vec<Box<dyn ToSql>>) -> String {
        let clause = self.to_sql_clause(params.len() + 1);
        match self.value {
            FilterValue::DayRange { start, end } => {
                params.push(Box::new(start));
                params.push(Box::new(end));
            }
            FilterValue::IntSet(members) => {
                for member in members {
                    params.push(Box::new(member));
                }
            }
            FilterValue::KeySet(spellings) => {
                for spelling in spellings {
                    params.push(Box::new(spelling));
                }
            }
            FilterValue::BpmRange { min, max } => {
                params.push(Box::new(min));
                if let Some(max) = max {
                    params.push(Box::new(max));
                }
            }
            FilterValue::Genre { text, spellings } => {
                if self.op == Op::Contains {
                    params.push(Box::new(format!("%{text}%")));
                }
                for spelling in &spellings {
                    params.push(Box::new(genre_component_pattern(spelling)));
                }
            }
            value => params.push(Box::new(value)),
        }
        clause
    }

    /// The clause for this filter with its first parameter at `?{param_idx}`
    /// (a [`FilterValue::DayRange`] takes `param_idx` and `param_idx + 1`).
    pub fn to_sql_clause(&self, param_idx: usize) -> String {
        if let FilterValue::IntSet(members) = &self.value {
            let placeholders: Vec<String> = (0..members.len())
                .map(|i| format!("?{}", param_idx + i))
                .collect();
            let not = if self.op == Op::Neq { "NOT " } else { "" };
            return format!("{} {not}IN ({})", self.sql_column, placeholders.join(", "));
        }
        if let FilterValue::KeySet(spellings) = &self.value {
            let placeholders: Vec<String> = (0..spellings.len())
                .map(|i| format!("?{}", param_idx + i))
                .collect();
            let not = if self.op == Op::Neq { "NOT " } else { "" };
            return format!(
                "initial_key COLLATE NOCASE {not}IN ({})",
                placeholders.join(", ")
            );
        }
        if let FilterValue::BpmRange { max, .. } = &self.value {
            let inside = match max {
                Some(_) => format!("bpm >= ?{param_idx} AND bpm < ?{}", param_idx + 1),
                None => format!("bpm >= ?{param_idx}"),
            };
            return if self.op == Op::Neq {
                format!("(bpm > 0 AND NOT ({inside}))")
            } else {
                format!("(bpm > 0 AND {inside})")
            };
        }
        if let FilterValue::Genre { spellings, .. } = &self.value {
            return genre_clause(&self.op, param_idx, spellings.len());
        }
        if let FilterValue::DayRange { .. } = self.value {
            let col = self.sql_column;
            let inside = format!("{col} >= ?{param_idx} AND {col} < ?{}", param_idx + 1);
            return if self.op == Op::Neq {
                // A never-set date is outside every day. NOT NULL is NULL,
                // so default that case to "matches".
                format!("COALESCE(NOT ({inside}), 1)")
            } else {
                format!("({inside})")
            };
        }
        if is_date_column(self.sql_column) && matches!(self.op, Op::Lt | Op::Lte | Op::Neq) {
            // A never-played song is older than any date.
            return format!(
                "({col} IS NULL OR {col} {op} ?{param_idx})",
                col = self.sql_column,
                op = self.op.to_sql()
            );
        }
        if self.sql_column == "artist_tag" {
            format!(
                "COALESCE(NULLIF(album_artist, ''), artist) IN (SELECT artist_key FROM artist_profiles, json_each(artist_profiles.tags) WHERE json_each.value {} ?{})",
                self.op.to_sql(),
                param_idx
            )
        } else if self.sql_column == "artist_country" {
            // An artist with no country is outside every country, so `!=`
            // also keeps them (NOT IN a subquery that never lists them).
            let membership = if self.op == Op::Neq { "NOT IN" } else { "IN" };
            format!(
                "COALESCE(NULLIF(album_artist, ''), artist) {membership} (SELECT artist_key FROM artist_profiles WHERE country = ?{param_idx})"
            )
        } else if self.sql_column == "language" {
            match self.op {
                Op::Eq => format!(
                    "(language = ?{param_idx} OR language LIKE ?{param_idx} || '; %' OR language LIKE '%; ' || ?{param_idx} || '; %' OR language LIKE '%; ' || ?{param_idx})"
                ),
                Op::Neq => format!(
                    "NOT (language = ?{param_idx} OR language LIKE ?{param_idx} || '; %' OR language LIKE '%; ' || ?{param_idx} || '; %' OR language LIKE '%; ' || ?{param_idx})"
                ),
                Op::Contains => format!("language LIKE ?{param_idx}"),
                _ => format!("language {} ?{param_idx}", self.op.to_sql()),
            }
        } else if self.sql_column == "onedrive_folder" {
            // OneDrive songs are located by drive item, not by path, so the folder
            // is its item and everything below it.
            let membership = if self.op == Op::Neq { "NOT IN" } else { "IN" };
            format!(
                "path {membership} (WITH RECURSIVE {} SELECT {} FROM under)",
                crate::onedrive::music_source::items_under_source(&format!("?{param_idx}")),
                crate::onedrive::music_source::location_sql("drive_id", "item_id"),
            )
        } else if self.sql_column == "path" {
            // "This folder or below it". `_` and `%` are ordinary characters in a
            // folder's name, so the LIKE pattern escapes them.
            let below = format!(
                "REPLACE(REPLACE(REPLACE(?{param_idx}, '!', '!!'), '%', '!%'), '_', '!_') || '/%' ESCAPE '!'"
            );
            let inside = format!(
                "(REPLACE(path, '\\', '/') = ?{param_idx} OR REPLACE(path, '\\', '/') LIKE {below})"
            );
            match self.op {
                Op::Eq => inside,
                Op::Neq => format!("NOT {inside}"),
                Op::Contains => format!("REPLACE(path, '\\', '/') LIKE ?{param_idx}"),
                _ => format!("REPLACE(path, '\\', '/') {} ?{param_idx}", self.op.to_sql()),
            }
        } else {
            format!("{} {} ?{}", self.sql_column, self.op.to_sql(), param_idx)
        }
    }
}

/// `LIKE` pattern (for `ESCAPE '\'`) matching `spelling` as one whole
/// `;`-delimited component of a padded genre column, see [`genre_clause`].
fn genre_component_pattern(spelling: &str) -> String {
    let mut pattern = String::with_capacity(spelling.len() + 4);
    pattern.push_str("%;");
    for ch in spelling.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push_str(";%");
    pattern
}

/// The clause for a `genre:` filter whose parameters start at `?{first}`:
/// `Contains` binds a substring pattern first, then every op binds one
/// component pattern per spelling (see [`genre_component_pattern`]). The
/// column is padded with `;` and its `; ` separators normalised so a spelling
/// matches only a whole component, as `parse_multi_value` would split it —
/// `Rock` must not match `Prog Rock`. `!=` also selects songs with no genre.
fn genre_clause(op: &Op, first: usize, spellings: usize) -> String {
    let substring = *op == Op::Contains;
    let first_component = first + usize::from(substring);
    let components = (first_component..first_component + spellings).map(|i| {
        format!(
            "(';' || REPLACE(REPLACE(genre, '; ', ';'), ' ;', ';') || ';') LIKE ?{i} ESCAPE '\\'"
        )
    });
    let any = substring
        .then(|| format!("genre LIKE ?{first}"))
        .into_iter()
        .chain(components)
        .collect::<Vec<_>>()
        .join(" OR ");
    if *op == Op::Neq {
        format!("COALESCE(NOT ({any}), 1)")
    } else {
        format!("({any})")
    }
}

/// A query split into its two independent match modes: `bare_terms` (ANDed
/// full-text substring matches against title/artist/album) and
/// `field_filters` (ANDed structured comparisons). Both lists apply
/// together — there's no OR between terms or filters.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ParsedQuery {
    pub bare_terms: Vec<String>,
    pub field_filters: Vec<FieldFilter>,
}

impl ParsedQuery {
    /// Whether any filter reads the genre column and so needs
    /// [`Self::resolve_genre_aliases`] to see the alias table.
    pub fn has_genre_filter(&self) -> bool {
        self.field_filters
            .iter()
            .any(|f| matches!(f.value, FilterValue::Genre { .. }))
    }

    /// Widens every `genre:` filter to the aliases of the genre it names
    /// (#1995), so a smart playlist or search agrees with the genre browser.
    /// Parsing stays database-free; callers pass the alias table they loaded.
    pub fn resolve_genre_aliases(&mut self, aliases: &GenreAliases) {
        for filter in &mut self.field_filters {
            if let FilterValue::Genre { text, spellings } = &mut filter.value {
                let mut members: Vec<String> = aliases.members_of(text).into_iter().collect();
                members.sort();
                *spellings = members;
            }
        }
    }
}

/// Parse a raw search-box or smart-playlist-rule string per the grammar
/// documented at the top of this module. Never fails — tokens that don't
/// parse as a recognized `field:value` filter are treated as bare terms
/// instead (quotes stripped), so malformed input degrades to a plain-text
/// search rather than being rejected.
pub fn parse_query(raw_query: &str) -> ParsedQuery {
    parse_query_at(raw_query, crate::clock::local_now().date())
}

/// [`parse_query`] with the local date injected, which relative date values
/// (`-30d`) resolve against.
pub fn parse_query_at(raw_query: &str, today: Date) -> ParsedQuery {
    let mut parsed = ParsedQuery::default();
    let tokens = tokenize(raw_query);

    for token in tokens {
        if let Some(bounds) = expand_range(&token) {
            let filters: Vec<FieldFilter> = bounds
                .iter()
                .filter_map(|bound| parse_field_filter(bound, today))
                .collect();
            if filters.len() == bounds.len() {
                parsed.field_filters.extend(filters);
                continue;
            }
        }
        if let Some(filter) = parse_field_filter(&token, today) {
            parsed.field_filters.push(filter);
        } else {
            let clean = token.trim_matches('"').trim_matches('\'').trim();
            if !clean.is_empty() {
                parsed.bare_terms.push(clean.to_string());
            }
        }
    }

    parsed
}

fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut quote_char = ' ';
    let mut quote_count = 0;
    let mut escaped = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && !escaped {
            escaped = true;
            current.push(ch);
            i += 1;
            continue;
        }

        if (ch == '"' || ch == '\'') && !escaped {
            if in_quotes && ch == quote_char {
                let mut count = 0;
                while i + count < chars.len() && chars[i + count] == quote_char {
                    count += 1;
                }
                if count >= quote_count {
                    for _ in 0..count {
                        current.push(quote_char);
                    }
                    i += count;
                    in_quotes = false;
                    quote_char = ' ';
                    quote_count = 0;
                    escaped = false;
                    continue;
                } else {
                    current.push(ch);
                    i += 1;
                    escaped = false;
                    continue;
                }
            } else if !in_quotes {
                let mut count = 0;
                while i + count < chars.len() && chars[i + count] == ch {
                    count += 1;
                }
                let next_char = if i + count < chars.len() {
                    Some(chars[i + count])
                } else {
                    None
                };
                if count == 2 && next_char.is_none_or(|nc| nc.is_whitespace() || nc == ';') {
                    current.push(ch);
                    current.push(ch);
                    i += 2;
                    escaped = false;
                    continue;
                }
                in_quotes = true;
                quote_char = ch;
                quote_count = count;
                for _ in 0..count {
                    current.push(ch);
                }
                i += count;
                escaped = false;
                continue;
            }
        }

        if ch.is_whitespace() && !in_quotes {
            if !current.trim().is_empty() {
                tokens.push(current.trim().to_string());
                current.clear();
            }
        } else {
            current.push(ch);
        }
        escaped = false;
        i += 1;
    }
    if !current.trim().is_empty() {
        tokens.push(current.trim().to_string());
    }

    tokens
}

/// The spec token matching `value` exactly in `field`, quoted so that
/// [`parse_query`] reads the same text back, spaces and quotes included.
pub(crate) fn exact_token(field: &str, value: &str) -> String {
    let quoted = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("{field}:=\"{quoted}\"")
}

fn strip_enclosing_quotes(mut s: &str) -> &str {
    loop {
        let trimmed = s.trim();
        if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
        {
            s = &trimmed[1..trimmed.len() - 1];
        } else {
            return trimmed;
        }
    }
}

fn parse_op_and_raw_value(raw: &str, is_numeric: bool) -> (Op, String) {
    let raw_trimmed = strip_enclosing_quotes(raw);
    let (op, after_op) = if let Some(rest) = raw_trimmed.strip_prefix(">=") {
        (Op::Gte, rest)
    } else if let Some(rest) = raw_trimmed.strip_prefix("<=") {
        (Op::Lte, rest)
    } else if let Some(rest) = raw_trimmed.strip_prefix("!=") {
        (Op::Neq, rest)
    } else if let Some(rest) = raw_trimmed.strip_prefix('>') {
        (Op::Gt, rest)
    } else if let Some(rest) = raw_trimmed.strip_prefix('<') {
        (Op::Lt, rest)
    } else if let Some(rest) = raw_trimmed.strip_prefix('=') {
        (Op::Eq, rest)
    } else if is_numeric {
        (Op::Eq, raw_trimmed)
    } else {
        (Op::Contains, raw_trimmed)
    };

    let inner = strip_enclosing_quotes(after_op);
    let unescaped = inner
        .replace("\\\"", "\"")
        .replace("\\'", "'")
        .replace("\\\\", "\\");
    let clean = strip_enclosing_quotes(&unescaped);
    (op, clean.to_string())
}

/// Map a user-facing field alias to its SQL column and whether it compares
/// numerically; `None` for anything that isn't a filterable field.
fn resolve_field(field: &str) -> Option<(&'static str, bool)> {
    Some(match field {
        "artist" => ("COALESCE(NULLIF(album_artist, ''), artist)", false),
        "album_artist" => ("album_artist", false),
        "album" => ("album", false),
        "title" => ("title", false),
        "genre" => ("genre", false),
        "composer" => ("composer", false),
        "year" => ("year", true),
        "originalyear" | "original_year" => ("originalyear", true),
        "bitrate" => ("bitrate", true),
        "track" | "track_number" => ("track", true),
        "disc" | "disc_number" => ("disc", true),
        "rating" | "stars" => ("rating", true),
        "playcount" | "plays" | "play_count" => ("playcount", true),
        "skipcount" | "skips" | "skip_count" => ("skipcount", true),
        "lastplayed" | "last_played" => ("lastplayed", true),
        "added" => ("added", true),
        "duration" | "length" => ("length_nanosec", true),
        "bpm" => ("bpm", true),
        "tempo" => ("bpm", false),
        "key" | "initial_key" => ("initial_key", false),
        "samplerate" | "sample_rate" => ("samplerate", true),
        "bitdepth" | "bit_depth" => ("bitdepth", true),
        "channels" => ("channels", true),
        "compilation" => ("compilation", true),
        "artist_tag" | "artist-tag" | "artisttag" | "artist_tags" | "tag" | "tags" => {
            ("artist_tag", false)
        }
        "country" | "artist_country" | "artist-country" => ("artist_country", false),
        "language" | "lang" => ("language", false),
        "lyrics" | "lyric" => ("lyrics", false),
        "folder" | "subfolder" | "directory" | "path" => ("path", false),
        // A picked OneDrive folder, by its id in `onedrive_sources` (#2824).
        "onedrive" | "onedrive_folder" => ("onedrive_folder", true),
        "format" | "codec" => ("filetype", false),
        "lossless" => ("filetype", false),
        _ => return None,
    })
}

/// Split a `field:a..b` range token on a numeric or date field into
/// `field:>=a` and `field:<=b` (an empty end is dropped). `None` if the
/// token isn't a range.
fn expand_range(token: &str) -> Option<Vec<String>> {
    let (field_part, val_part) = token.split_at(token.find(':')?);
    let field = field_part.trim().to_lowercase();
    let (column, is_numeric) = resolve_field(&field)?;
    if !is_numeric && !is_date_column(column) {
        return None;
    }
    let val = strip_enclosing_quotes(&val_part[1..]);
    if val.starts_with(['>', '<', '=', '!']) {
        return None;
    }
    let (lo, hi) = val.split_once("..")?;
    let (lo, hi) = (lo.trim(), hi.trim());
    let mut bounds = Vec::new();
    if !lo.is_empty() {
        bounds.push(format!("{field}:>={lo}"));
    }
    if !hi.is_empty() {
        bounds.push(format!("{field}:<={hi}"));
    }
    (!bounds.is_empty()).then_some(bounds)
}

/// Read a `bitrate`/`samplerate` value with an optional unit. `bitrate` is
/// stored in kbps (`320`, `320k`, `320 kbps`; a bare value of 10000 or more
/// is taken as bps), `samplerate` in Hz (`96000`, `96k`, `44.1khz`, `48000hz`).
fn parse_quantity(raw: &str, sql_column: &str) -> Option<i64> {
    let lower = raw.trim().to_lowercase();
    let (number, kilo) = if let Some(n) = lower.strip_suffix("kbps").or(lower.strip_suffix("khz")) {
        (n, true)
    } else if let Some(n) = lower.strip_suffix("hz") {
        (n, false)
    } else if let Some(n) = lower.strip_suffix('k') {
        (n, true)
    } else {
        (lower.as_str(), false)
    };
    let value: f64 = number.trim().parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let scaled = match (sql_column, kilo) {
        ("samplerate", true) => value * 1000.0,
        ("bitrate", false) if value >= 10_000.0 => value / 1000.0,
        _ => value,
    };
    Some(scaled.round() as i64)
}

/// Resolve a `format:` / `lossless:` value to an `IN` / `NOT IN` over the
/// `filetype` codes it selects (`lossless:false` is the lossless set negated).
fn parse_filetype_filter(field: &str, raw: &str, op: &Op) -> Option<(Op, FilterValue)> {
    if !matches!(op, Op::Eq | Op::Neq | Op::Contains) {
        return None;
    }
    let (types, mut negated) = if field == "lossless" {
        let wanted = match raw.to_lowercase().as_str() {
            "true" | "yes" | "1" => true,
            "false" | "no" | "0" => false,
            _ => return None,
        };
        (FileType::lossless_types(), !wanted)
    } else {
        (FileType::from_token(raw), false)
    };
    if types.is_empty() {
        return None;
    }
    if *op == Op::Neq {
        negated = !negated;
    }
    let codes = types.into_iter().map(|t| t as i64).collect();
    let op = if negated { Op::Neq } else { Op::Eq };
    Some((op, FilterValue::IntSet(codes)))
}

fn parse_field_filter(token: &str, today: Date) -> Option<FieldFilter> {
    let colon_idx = token.find(':')?;
    let (field_part, val_part) = token.split_at(colon_idx);
    let field_clean = field_part.trim().to_lowercase();
    if field_clean.is_empty() {
        return None;
    }

    let (sql_column, is_numeric) = resolve_field(&field_clean)?;

    let (op, raw_val) = parse_op_and_raw_value(val_part[1..].trim(), is_numeric);
    if raw_val.is_empty() {
        return None;
    }

    if sql_column == "filetype" {
        let (op, value) = parse_filetype_filter(&field_clean, &raw_val, &op)?;
        return Some(FieldFilter {
            field: field_clean,
            sql_column,
            is_numeric,
            op,
            value,
        });
    }

    if field_clean == "tempo" {
        let (min, max) = crate::playlist::tempo_buckets::bpm_range_for_token(&raw_val)?;
        let op = match op {
            Op::Eq | Op::Contains => Op::Eq,
            Op::Neq => Op::Neq,
            _ => return None,
        };
        return Some(FieldFilter {
            field: field_clean,
            sql_column,
            is_numeric,
            op,
            value: FilterValue::BpmRange { min, max },
        });
    }

    if is_date_column(sql_column) {
        if let Some((op, value)) =
            parse_day(&raw_val, today).and_then(|day| day_comparison(&op, day))
        {
            return Some(FieldFilter {
                field: field_clean,
                sql_column,
                is_numeric,
                op,
                value,
            });
        }
    }

    if sql_column == "artist_country" {
        // An ISO alpha-2 code, matched whole (`country:ca`, `country:!=us`);
        // a substring match would make `country:c` select half the world.
        let op = match op {
            Op::Eq | Op::Contains => Op::Eq,
            Op::Neq => Op::Neq,
            _ => return None,
        };
        let code = crate::profiles::normalize_country_code(Some(raw_val.as_str()))?;
        return Some(FieldFilter {
            field: field_clean,
            sql_column,
            is_numeric,
            op,
            value: FilterValue::Text(code),
        });
    }

    let value = if sql_column == "genre" && matches!(op, Op::Contains | Op::Eq | Op::Neq) {
        FilterValue::Genre {
            spellings: vec![raw_val.trim().to_lowercase()],
            text: raw_val,
        }
    } else if let Some(key) = (sql_column == "initial_key"
        && matches!(op, Op::Contains | Op::Eq | Op::Neq))
    .then(|| luminous_analysis::KeySignature::parse(&raw_val))
    .flatten()
    {
        // A recognisable key matches that key however a tag spells it, not as a substring.
        FilterValue::KeySet(key.spellings())
    } else if sql_column == "path" {
        let clean_path = strip_enclosing_quotes(&raw_val);
        let mut normalized_val = clean_path.replace('\\', "/");
        if normalized_val.len() > 1 && normalized_val.ends_with('/') {
            normalized_val.pop();
        }
        if op == Op::Contains {
            FilterValue::Text(format!("%{normalized_val}%"))
        } else {
            FilterValue::Text(normalized_val)
        }
    } else if sql_column == "length_nanosec" {
        FilterValue::Int(parse_duration_ns(&raw_val)?)
    } else if matches!(sql_column, "bitrate" | "samplerate") {
        FilterValue::Int(parse_quantity(&raw_val, sql_column)?)
    } else if sql_column == "onedrive_folder" {
        if raw_val.is_empty() {
            return None;
        }
        if let Ok(i) = raw_val.parse::<i64>() {
            FilterValue::Int(i)
        } else {
            FilterValue::Text(raw_val)
        }
    } else if is_numeric {
        if let Ok(i) = raw_val.parse::<i64>() {
            FilterValue::Int(i)
        } else if let Ok(f) = raw_val.parse::<f64>() {
            FilterValue::Float(f)
        } else {
            return None;
        }
    } else if op == Op::Contains {
        FilterValue::Text(format!("%{raw_val}%"))
    } else {
        FilterValue::Text(raw_val)
    };

    Some(FieldFilter {
        field: field_clean,
        sql_column,
        is_numeric,
        op,
        value,
    })
}

/// Rewrites `onedrive:<id>` / `onedrive:=<id>` / `onedrive:!=<id>` tokens in a
/// smart-playlist spec to portable `<field>:<op><drive_id>/<item_id>` tokens.
pub fn rewrite_onedrive_tokens<F>(spec: &str, mut resolve_source: F) -> String
where
    F: FnMut(i64) -> Option<(String, String)>,
{
    spec.split_whitespace()
        .map(|token| {
            rewrite_onedrive_token(token, &mut resolve_source).unwrap_or_else(|| token.to_string())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn rewrite_onedrive_token<F>(token: &str, resolve_source: &mut F) -> Option<String>
where
    F: FnMut(i64) -> Option<(String, String)>,
{
    let (field, val) = token.split_once(':')?;
    if !matches!(
        field.to_ascii_lowercase().as_str(),
        "onedrive" | "onedrive_folder"
    ) {
        return None;
    }
    let (op, rest) = if let Some(r) = val.strip_prefix("!=") {
        ("!=", r)
    } else if let Some(r) = val.strip_prefix('=') {
        ("=", r)
    } else {
        ("", val)
    };
    let source_id: i64 = rest.parse().ok()?;
    let (drive_id, item_id) = resolve_source(source_id)?;
    let drive_id = luminous_remote::onedrive::normalize_drive_id(&drive_id);
    Some(format!("{field}:{op}{drive_id}/{item_id}"))
}

/// Midnight starting `day` in the local time zone, as epoch seconds.
fn local_day_start(day: Date) -> Option<i64> {
    crate::clock::day_start_in_tz(day, &crate::clock::local_tz())
}

/// Read a date value: `YYYY-MM-DD`, or `-<n><unit>` counted back from
/// `today` (`d` days, `w` weeks, `m` months, `y` years). `None` for anything
/// else, including bare integers, which stay epoch timestamps.
fn parse_day(raw: &str, today: Date) -> Option<Date> {
    if let Ok(day) = Date::strptime("%Y-%m-%d", raw) {
        return Some(day);
    }
    let rest = raw.strip_prefix('-')?;
    let unit = rest.chars().last()?;
    let count: u32 = rest[..rest.len() - unit.len_utf8()].parse().ok()?;
    // Month arithmetic clamps to the end of a shorter month (Mar 31 - 1m =
    // Feb 28), and an out-of-range result is `None`.
    let back = match unit.to_ascii_lowercase() {
        'd' => Span::new().try_days(i64::from(count)),
        'w' => Span::new().try_weeks(i64::from(count)),
        'm' => Span::new().try_months(i64::from(count)),
        'y' => Span::new().try_years(i64::from(count)),
        _ => return None,
    };
    today.checked_sub(back.ok()?).ok()
}

/// Translate "`op` this calendar day" into a comparison against epoch
/// seconds: `>=` / `<` pin to the day's start, `>` / `<=` to the start of
/// the next day, `=` / `!=` to the whole day.
fn day_comparison(op: &Op, day: Date) -> Option<(Op, FilterValue)> {
    let start = local_day_start(day)?;
    let end = local_day_start(day.tomorrow().ok()?)?;
    Some(match op {
        Op::Gte => (Op::Gte, FilterValue::Int(start)),
        Op::Lt => (Op::Lt, FilterValue::Int(start)),
        Op::Gt => (Op::Gte, FilterValue::Int(end)),
        Op::Lte => (Op::Lt, FilterValue::Int(end)),
        Op::Neq => (Op::Neq, FilterValue::DayRange { start, end }),
        Op::Eq | Op::Contains => (Op::Eq, FilterValue::DayRange { start, end }),
    })
}

/// Parse a duration filter value as nanoseconds, matching `songs.length_nanosec`'s
/// unit. Accepts a bare integer of seconds, or `MM:SS`/`H:MM:SS` — the same
/// shorthand a user would type for a track length. Returns `None` on
/// anything else, which `parse_field_filter` propagates up so the whole
/// token falls back to a bare-term match instead of a duration filter.
pub fn parse_duration_ns(s: &str) -> Option<i64> {
    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() == 2 {
            let mins: i64 = parts[0].parse().ok()?;
            let secs: i64 = parts[1].parse().ok()?;
            Some((mins * 60 + secs) * 1_000_000_000)
        } else if parts.len() == 3 {
            let hours: i64 = parts[0].parse().ok()?;
            let mins: i64 = parts[1].parse().ok()?;
            let secs: i64 = parts[2].parse().ok()?;
            Some((hours * 3600 + mins * 60 + secs) * 1_000_000_000)
        } else {
            None
        }
    } else {
        let secs: i64 = s.parse().ok()?;
        Some(secs * 1_000_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_query() {
        let q = parse_query("rating:>=4 year:<2000 genre:jazz \"miles davis\"");
        assert_eq!(q.bare_terms, vec!["miles davis"]);
        assert_eq!(q.field_filters.len(), 3);

        assert_eq!(q.field_filters[0].field, "rating");
        assert_eq!(q.field_filters[0].op, Op::Gte);
        assert_eq!(q.field_filters[0].value, FilterValue::Int(4));

        assert_eq!(q.field_filters[1].field, "year");
        assert_eq!(q.field_filters[1].op, Op::Lt);
        assert_eq!(q.field_filters[1].value, FilterValue::Int(2000));

        assert_eq!(q.field_filters[2].field, "genre");
        assert_eq!(q.field_filters[2].op, Op::Contains);
        assert_eq!(
            q.field_filters[2].value,
            FilterValue::Genre {
                text: "jazz".to_string(),
                spellings: vec!["jazz".to_string()],
            }
        );
    }

    #[test]
    fn test_key_filter_is_spelling_independent() {
        let spellings = |query: &str| match parse_query(query).field_filters.remove(0).value {
            FilterValue::KeySet(s) => s,
            other => panic!("expected a key set for {query}, got {other:?}"),
        };
        let mut camelot = spellings("key:8A");
        let mut standard = spellings("key:Am");
        camelot.sort();
        standard.sort();
        assert_eq!(camelot, standard);
        // Enharmonic spellings are the same key.
        let mut sharp = spellings("key:C#");
        let mut flat = spellings("key:Db");
        sharp.sort();
        flat.sort();
        assert_eq!(sharp, flat);

        // Anything that isn't a key keeps the plain substring behaviour.
        assert_eq!(
            parse_query("key:xyz").field_filters[0].value,
            FilterValue::Text("%xyz%".to_string())
        );
    }

    #[test]
    fn test_key_filter_sql_clause() {
        let filter = parse_query("key:8A").field_filters.remove(0);
        let n = match &filter.value {
            FilterValue::KeySet(s) => s.len(),
            _ => unreachable!(),
        };
        let mut params: Vec<Box<dyn ToSql>> = Vec::new();
        let clause = filter.push_clause(&mut params);
        assert!(clause.starts_with("initial_key COLLATE NOCASE IN (?1"));
        assert_eq!(params.len(), n);
    }

    /// Songs (by bpm) that `tempo:{value}` selects, run against real SQLite.
    fn tempo_matches(value: &str, bpms: &[Option<f64>]) -> Vec<Option<f64>> {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE songs (id INTEGER PRIMARY KEY, bpm REAL)", [])
            .unwrap();
        for bpm in bpms {
            conn.execute("INSERT INTO songs (bpm) VALUES (?1)", [bpm])
                .unwrap();
        }
        let q = parse_query(&format!("tempo:{value}"));
        assert_eq!(q.field_filters.len(), 1, "tempo:{value} should parse");
        let mut params: Vec<Box<dyn ToSql>> = Vec::new();
        let clause = q
            .field_filters
            .into_iter()
            .next()
            .unwrap()
            .push_clause(&mut params);
        let mut stmt = conn
            .prepare(&format!("SELECT bpm FROM songs WHERE {clause} ORDER BY id"))
            .unwrap();
        let refs: Vec<&dyn ToSql> = params.iter().map(|p| p.as_ref()).collect();
        stmt.query_map(refs.as_slice(), |r| r.get::<_, Option<f64>>(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    #[test]
    fn test_tempo_filter_selects_exactly_one_bucket_per_song() {
        let bpms = [
            None,
            Some(0.0),
            Some(55.0),
            Some(59.9),
            Some(60.0),
            Some(90.0),
            Some(115.0),
            Some(130.0),
            Some(149.9),
            Some(150.0),
            Some(200.0),
        ];
        let with_bpm: Vec<Option<f64>> = bpms
            .iter()
            .copied()
            .filter(|b| b.is_some_and(|v| v > 0.0))
            .collect();
        let tokens = [
            "slow",
            "down-tempo",
            "mid-tempo",
            "uptempo",
            "high-energy",
            "extreme",
        ];
        let mut seen: Vec<Option<f64>> = Vec::new();
        for token in tokens {
            let is = tempo_matches(token, &bpms);
            let is_not = tempo_matches(&format!("!={token}"), &bpms);
            // "is not" is the exact complement among songs that have a BPM.
            assert_eq!(is.len() + is_not.len(), with_bpm.len(), "{token}");
            seen.extend(is);
        }
        seen.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(
            seen, with_bpm,
            "every song with a BPM is in exactly one bucket"
        );
    }

    #[test]
    fn test_tempo_filter_boundaries_are_half_open() {
        let bpms = [Some(59.9), Some(60.0), Some(89.9), Some(90.0)];
        assert_eq!(
            tempo_matches("down-tempo", &bpms),
            vec![Some(60.0), Some(89.9)]
        );
        assert_eq!(
            tempo_matches("Down-Tempo", &bpms),
            vec![Some(60.0), Some(89.9)]
        );
        assert_eq!(tempo_matches("=mid-tempo", &bpms), vec![Some(90.0)]);
    }

    #[test]
    fn test_tempo_filter_rejects_unknown_token_and_ordering_ops() {
        assert!(parse_query("tempo:blistering").field_filters.is_empty());
        assert!(parse_query("tempo:>=extreme").field_filters.is_empty());
        assert!(parse_query("tempo:").field_filters.is_empty());
    }

    #[test]
    fn test_parse_extended_tag_fields() {
        // Ranges aren't a single-token construct — the Smart Playlist builder
        // composes them as two separate >=/<= filters on the same field.
        let q = parse_query("bpm:>=120 bpm:<=130 key:Am album_artist:Various compilation:1");
        assert_eq!(q.field_filters.len(), 5);
        assert_eq!(q.field_filters[0].sql_column, "bpm");
        assert_eq!(q.field_filters[0].op, Op::Gte);
        assert_eq!(q.field_filters[0].value, FilterValue::Int(120));
        assert_eq!(q.field_filters[1].sql_column, "bpm");
        assert_eq!(q.field_filters[1].op, Op::Lte);

        assert_eq!(q.field_filters[2].field, "key");
        assert_eq!(q.field_filters[2].sql_column, "initial_key");
        assert_eq!(q.field_filters[2].op, Op::Contains);
        match &q.field_filters[2].value {
            FilterValue::KeySet(spellings) => assert!(spellings.contains(&"8A".to_string())),
            other => panic!("expected a key set, got {other:?}"),
        }

        assert_eq!(q.field_filters[3].field, "album_artist");
        assert_eq!(q.field_filters[3].sql_column, "album_artist");

        assert_eq!(q.field_filters[4].sql_column, "compilation");
        assert_eq!(q.field_filters[4].value, FilterValue::Int(1));
    }

    #[test]
    fn test_parse_duration() {
        assert_eq!(parse_duration_ns("3:45"), Some(225_000_000_000));
        assert_eq!(parse_duration_ns("1:02:03"), Some(3_723_000_000_000));
        assert_eq!(parse_duration_ns("180"), Some(180_000_000_000));
    }

    #[test]
    fn test_parse_lyrics_filter() {
        // Both aliases should resolve to the `lyrics` column via LIKE (Contains).
        let q = parse_query("lyrics:hello");
        assert_eq!(q.bare_terms, Vec::<String>::new());
        assert_eq!(q.field_filters.len(), 1);
        assert_eq!(q.field_filters[0].field, "lyrics");
        assert_eq!(q.field_filters[0].sql_column, "lyrics");
        assert_eq!(q.field_filters[0].op, Op::Contains);
        assert_eq!(
            q.field_filters[0].value,
            FilterValue::Text("%hello%".to_string())
        );
        assert_eq!(q.field_filters[0].to_sql_clause(1), "lyrics LIKE ?1");

        // Singular alias
        let q2 = parse_query("lyric:world");
        assert_eq!(q2.field_filters.len(), 1);
        assert_eq!(q2.field_filters[0].sql_column, "lyrics");

        // Lyrics: filter must NOT bleed into bare-term FTS search
        let q3 = parse_query("lyrics:heart blue");
        assert_eq!(q3.bare_terms, vec!["blue"]);
        assert_eq!(q3.field_filters.len(), 1);
        assert_eq!(q3.field_filters[0].sql_column, "lyrics");
    }

    #[test]
    fn test_parse_artist_tag_filter() {
        let q = parse_query("artist-tag:canadian tag:country");
        assert_eq!(q.field_filters.len(), 2);
        assert_eq!(q.field_filters[0].field, "artist-tag");
        assert_eq!(q.field_filters[0].sql_column, "artist_tag");
        assert_eq!(q.field_filters[0].op, Op::Contains);
        assert_eq!(
            q.field_filters[0].value,
            FilterValue::Text("%canadian%".to_string())
        );
        assert_eq!(
            q.field_filters[0].to_sql_clause(1),
            "COALESCE(NULLIF(album_artist, ''), artist) IN (SELECT artist_key FROM artist_profiles, json_each(artist_profiles.tags) WHERE json_each.value LIKE ?1)"
        );

        assert_eq!(q.field_filters[1].field, "tag");
        assert_eq!(q.field_filters[1].sql_column, "artist_tag");
    }

    #[test]
    fn test_parse_onedrive_folder_filter() {
        let q = parse_query("onedrive:=5");
        assert_eq!(q.field_filters.len(), 1);
        assert_eq!(q.field_filters[0].sql_column, "onedrive_folder");
        assert_eq!(q.field_filters[0].value, FilterValue::Int(5));
        assert!(q.field_filters[0]
            .to_sql_clause(1)
            .starts_with("path IN (WITH RECURSIVE under"));
        let q = parse_query("onedrive:!=5");
        assert!(q.field_filters[0]
            .to_sql_clause(1)
            .starts_with("path NOT IN (WITH RECURSIVE under"));
        let q = parse_query("onedrive:=drive1/item1");
        assert_eq!(q.field_filters.len(), 1);
        assert_eq!(
            q.field_filters[0].value,
            FilterValue::Text("drive1/item1".to_string())
        );
    }

    #[test]
    fn test_rewrite_onedrive_tokens() {
        let rewritten = super::rewrite_onedrive_tokens("rating:>=4 onedrive:=5", |id| {
            (id == 5).then(|| ("drv".to_string(), "itm".to_string()))
        });
        assert_eq!(rewritten, "rating:>=4 onedrive:=drv/itm");
    }

    #[test]
    fn test_rewrite_onedrive_tokens_lowercases_drive_but_not_item() {
        let rewritten = super::rewrite_onedrive_tokens("onedrive:=5", |_| {
            Some(("751D3EDC".to_string(), "751D3EDC!sAb".to_string()))
        });
        assert_eq!(rewritten, "onedrive:=751d3edc/751D3EDC!sAb");
    }

    #[test]
    fn test_parse_country_filter() {
        let q = parse_query("country:ca");
        assert_eq!(q.field_filters.len(), 1);
        assert_eq!(q.field_filters[0].sql_column, "artist_country");
        assert_eq!(q.field_filters[0].op, Op::Eq);
        assert_eq!(
            q.field_filters[0].value,
            FilterValue::Text("CA".to_string())
        );
        assert_eq!(
            q.field_filters[0].to_sql_clause(1),
            "COALESCE(NULLIF(album_artist, ''), artist) IN (SELECT artist_key FROM artist_profiles WHERE country = ?1)"
        );

        let neq = parse_query("country:!=us");
        assert_eq!(neq.field_filters[0].op, Op::Neq);
        assert!(neq.field_filters[0].to_sql_clause(1).contains("NOT IN"));

        // Not a two-letter code: not a country filter.
        assert!(parse_query("country:canada").field_filters.is_empty());
    }

    #[test]
    fn test_parse_folder_filter() {
        let q = parse_query("folder:\"Radio Downloads\"");
        assert_eq!(q.field_filters.len(), 1);
        assert_eq!(q.field_filters[0].field, "folder");
        assert_eq!(q.field_filters[0].sql_column, "path");
        assert_eq!(q.field_filters[0].op, Op::Contains);
        assert_eq!(
            q.field_filters[0].value,
            FilterValue::Text("%Radio Downloads%".to_string())
        );
        assert_eq!(
            q.field_filters[0].to_sql_clause(1),
            "REPLACE(path, '\\', '/') LIKE ?1"
        );

        // Windows path slashes normalized in filter value
        let q2 = parse_query("path:\"Music\\Radio Downloads\"");
        assert_eq!(q2.field_filters.len(), 1);
        assert_eq!(
            q2.field_filters[0].value,
            FilterValue::Text("%Music/Radio Downloads%".to_string())
        );

        // Folder path with spaces and internal quotes (e.g. station name in path)
        let q3 = parse_query(
            "folder:\"/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \\\"The Lizard\\\" Kelowna, BC\"",
        );
        assert_eq!(q3.field_filters.len(), 1);
        assert_eq!(
            q3.field_filters[0].value,
            FilterValue::Text(
                "%/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \"The Lizard\" Kelowna, BC%"
                    .to_string()
            )
        );

        // Exact folder match with equals operator
        let q4 = parse_query("folder:=\"/home/esoltys/Music/Shortwave/SomaFM PopTron\"");
        assert_eq!(q4.field_filters.len(), 1);
        assert_eq!(q4.field_filters[0].op, Op::Eq);
        assert_eq!(
            q4.field_filters[0].value,
            FilterValue::Text("/home/esoltys/Music/Shortwave/SomaFM PopTron".to_string())
        );
        assert_eq!(
            q4.field_filters[0].to_sql_clause(1),
            "(REPLACE(path, '\\', '/') = ?1 OR REPLACE(path, '\\', '/') LIKE REPLACE(REPLACE(REPLACE(?1, '!', '!!'), '%', '!%'), '_', '!_') || '/%' ESCAPE '!')"
        );

        // Double-quoted path from file picker
        let q5 = parse_query("folder:=\"\"/home/esoltys/Music/Shortwave/SomaFM PopTron\"\"");
        assert_eq!(q5.field_filters.len(), 1);
        assert_eq!(q5.field_filters[0].op, Op::Eq);
        assert_eq!(
            q5.field_filters[0].value,
            FilterValue::Text("/home/esoltys/Music/Shortwave/SomaFM PopTron".to_string())
        );

        // Double-quoted path with contains
        let q6 = parse_query("folder:\"\"/home/esoltys/Music/Shortwave/SomaFM PopTron\"\"");
        assert_eq!(q6.field_filters.len(), 1);
        assert_eq!(q6.field_filters[0].op, Op::Contains);
        assert_eq!(
            q6.field_filters[0].value,
            FilterValue::Text("%/home/esoltys/Music/Shortwave/SomaFM PopTron%".to_string())
        );

        // Folder equals with internal quotes in path
        let q7 = parse_query("folder:=\"/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \\\"The Lizard\\\" Kelowna, BC\"");
        assert_eq!(q7.field_filters.len(), 1);
        assert_eq!(q7.field_filters[0].op, Op::Eq);
        assert_eq!(
            q7.field_filters[0].value,
            FilterValue::Text(
                "/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \"The Lizard\" Kelowna, BC"
                    .to_string()
            )
        );

        // Windows path with equals operator and internal quotes
        let q8 = parse_query(
            "path:=\"C:\\Music\\Shortwave\\CKLZ-FM 104.7 \\\"The Lizard\\\" Kelowna, BC\"",
        );
        assert_eq!(q8.field_filters.len(), 1);
        assert_eq!(q8.field_filters[0].op, Op::Eq);
        assert_eq!(
            q8.field_filters[0].value,
            FilterValue::Text(
                "C:/Music/Shortwave/CKLZ-FM 104.7 \"The Lizard\" Kelowna, BC".to_string()
            )
        );

        // Not equals folder filter
        let q9 = parse_query("folder:!=\"/home/esoltys/Music/Shortwave/SomaFM PopTron\"");
        assert_eq!(q9.field_filters.len(), 1);
        assert_eq!(q9.field_filters[0].op, Op::Neq);
        assert_eq!(
            q9.field_filters[0].to_sql_clause(1),
            "NOT (REPLACE(path, '\\', '/') = ?1 OR REPLACE(path, '\\', '/') LIKE REPLACE(REPLACE(REPLACE(?1, '!', '!!'), '%', '!%'), '_', '!_') || '/%' ESCAPE '!')"
        );

        // Accumulated triple-quoted path recovery
        let q10 = parse_query("folder:=\"\\\"\\\"\\\"/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \\\"The Lizard\\\" Kelowna, BC\\\"\\\"\\\"\"");
        assert_eq!(q10.field_filters.len(), 1);
        assert_eq!(q10.field_filters[0].op, Op::Eq);
        assert_eq!(
            q10.field_filters[0].value,
            FilterValue::Text(
                "/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \"The Lizard\" Kelowna, BC"
                    .to_string()
            )
        );
    }

    // --- date values for `added` / `lastplayed` ---

    fn at(y: i16, m: i8, d: i8) -> Date {
        jiff::civil::date(y, m, d)
    }

    fn day_start(y: i16, m: i8, d: i8) -> i64 {
        local_day_start(jiff::civil::date(y, m, d)).unwrap()
    }

    fn only_filter(query: &str, today: Date) -> FieldFilter {
        let mut parsed = parse_query_at(query, today);
        assert!(
            parsed.bare_terms.is_empty(),
            "{query} fell back to bare terms"
        );
        assert_eq!(parsed.field_filters.len(), 1);
        parsed.field_filters.remove(0)
    }

    #[test]
    fn absolute_day_comparators_read_as_a_person_would() {
        let now = at(2026, 6, 15);
        let (start, end) = (day_start(2026, 1, 31), day_start(2026, 2, 1));

        let f = only_filter("added:>=2026-01-31", now);
        assert_eq!((f.op, f.value), (Op::Gte, FilterValue::Int(start)));
        let f = only_filter("added:>2026-01-31", now);
        assert_eq!((f.op, f.value), (Op::Gte, FilterValue::Int(end)));
        let f = only_filter("added:<2026-01-31", now);
        assert_eq!((f.op, f.value), (Op::Lt, FilterValue::Int(start)));
        let f = only_filter("added:<=2026-01-31", now);
        assert_eq!((f.op, f.value), (Op::Lt, FilterValue::Int(end)));
        // Bare date means "on that day".
        let f = only_filter("lastplayed:2026-01-31", now);
        assert_eq!(
            (f.op, f.value),
            (Op::Eq, FilterValue::DayRange { start, end })
        );
        let f = only_filter("lastplayed:!=2026-01-31", now);
        assert_eq!(
            (f.op, f.value),
            (Op::Neq, FilterValue::DayRange { start, end })
        );
    }

    #[test]
    fn relative_offsets_resolve_against_the_clock_to_a_day() {
        let now = at(2026, 3, 31);
        let cases = [
            ("-30d", (2026, 3, 1)),
            ("-2w", (2026, 3, 17)),
            ("-1m", (2026, 2, 28)), // month-end clamps
            ("-1y", (2025, 3, 31)),
            ("-0d", (2026, 3, 31)),
        ];
        for (offset, (y, m, d)) in cases {
            let f = only_filter(&format!("added:>={offset}"), now);
            assert_eq!(f.value, FilterValue::Int(day_start(y, m, d)), "{offset}");
        }
    }

    #[test]
    fn integers_and_junk_are_not_dates() {
        let now = at(2026, 6, 15);
        let f = only_filter("added:>=1700000000", now);
        assert_eq!((f.op, f.value), (Op::Gte, FilterValue::Int(1_700_000_000)));
        let f = only_filter("added:>=-5", now);
        assert_eq!(f.value, FilterValue::Int(-5));
        // Not a real date / unknown unit: the token degrades to a bare term.
        for bad in ["added:2026-02-30", "added:-3x", "added:-d"] {
            let parsed = parse_query_at(bad, now);
            assert!(parsed.field_filters.is_empty(), "{bad}");
        }
        // Other numeric fields never read dates.
        assert!(parse_query_at("year:2026-01-01", now)
            .field_filters
            .is_empty());
    }

    #[test]
    fn date_filters_match_songs_through_sql() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE songs (id INTEGER, lastplayed INTEGER)", [])
            .unwrap();
        let now = at(2026, 6, 15);
        let day = |y, m, d| day_start(y, m, d);
        // 1: never played, 2: long ago, 3: on 6/10 at noon, 4: today.
        for (id, lp) in [
            (1, None),
            (2, Some(day(2025, 1, 1) + 60)),
            (3, Some(day(2026, 6, 10) + 43_200)),
            (4, Some(day(2026, 6, 15) + 60)),
        ] {
            conn.execute(
                "INSERT INTO songs VALUES (?1, ?2)",
                rusqlite::params![id, lp],
            )
            .unwrap();
        }
        let ids = |query: &str| -> Vec<i64> {
            let mut params: Vec<Box<dyn ToSql>> = Vec::new();
            let clauses: Vec<String> = parse_query_at(query, now)
                .field_filters
                .into_iter()
                .map(|f| f.push_clause(&mut params))
                .collect();
            let sql = format!(
                "SELECT id FROM songs WHERE {} ORDER BY id",
                clauses.join(" AND ")
            );
            let refs: Vec<&dyn ToSql> = params.iter().map(|p| p.as_ref()).collect();
            let mut stmt = conn.prepare(&sql).unwrap();
            let rows = stmt.query_map(refs.as_slice(), |r| r.get(0)).unwrap();
            rows.map(|r| r.unwrap()).collect()
        };
        assert_eq!(ids("lastplayed:>=-7d"), vec![3, 4]); // the last 7 days
        assert_eq!(ids("lastplayed:<-7d"), vec![1, 2]); // not in the last 7 days, never-played included
        assert_eq!(ids("lastplayed:2026-06-10"), vec![3]);
        assert_eq!(ids("lastplayed:!=2026-06-10"), vec![1, 2, 4]);
        assert_eq!(ids("lastplayed:>2026-06-10"), vec![4]);
        assert_eq!(
            ids("lastplayed:>=2026-06-01 lastplayed:<=2026-06-10"),
            vec![3]
        );
    }

    fn technical_ids(query: &str) -> Vec<i64> {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute(
            "CREATE TABLE songs (id INTEGER, filetype INTEGER, bitrate INTEGER, samplerate INTEGER, year INTEGER, added INTEGER)",
            [],
        )
        .unwrap();
        let now = at(2026, 6, 15);
        let day = |y, m, d| day_start(y, m, d) + 60;
        // 1: MP3 320k, 2: FLAC 96k, 3: ALAC 44.1k, 4: Opus 128k, 5: WAV
        for (id, ft, br, sr, yr, added) in [
            (1, 1, 320, 44100, 1975, day(2026, 6, 10)),
            (2, 2, 2400, 96000, 1985, day(2025, 12, 1)),
            (3, 8, 900, 44100, 1979, day(2026, 1, 1)),
            (4, 5, 128, 48000, 2020, day(2026, 6, 14)),
            (5, 10, 1411, 44100, 1970, day(2024, 1, 1)),
        ] {
            conn.execute(
                "INSERT INTO songs VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![id, ft, br, sr, yr, added],
            )
            .unwrap();
        }
        let mut params: Vec<Box<dyn ToSql>> = Vec::new();
        let clauses: Vec<String> = parse_query_at(query, now)
            .field_filters
            .into_iter()
            .map(|f| f.push_clause(&mut params))
            .collect();
        let sql = format!(
            "SELECT id FROM songs WHERE {} ORDER BY id",
            clauses.join(" AND ")
        );
        let refs: Vec<&dyn ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let mut stmt = conn.prepare(&sql).unwrap();
        let rows = stmt.query_map(refs.as_slice(), |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn format_and_lossless_select_filetypes() {
        assert_eq!(technical_ids("format:flac"), vec![2]);
        assert_eq!(technical_ids("format:FLAC"), vec![2]);
        assert_eq!(technical_ids("format:m4a"), vec![3]);
        assert_eq!(technical_ids("format:!=mp3"), vec![2, 3, 4, 5]);
        assert_eq!(technical_ids("lossless:true"), vec![2, 3, 5]);
        assert_eq!(technical_ids("lossless:false"), vec![1, 4]);
        // An unknown format is not a filter; it degrades to a bare term.
        let q = parse_query("format:nonsense");
        assert!(q.field_filters.is_empty());
        assert_eq!(q.bare_terms, vec!["format:nonsense"]);
        assert!(parse_query("lossless:maybe").field_filters.is_empty());
    }

    #[test]
    fn bitrate_and_samplerate_accept_units() {
        assert_eq!(technical_ids("bitrate:>=320k"), vec![1, 2, 3, 5]);
        assert_eq!(technical_ids("bitrate:\"<=192 kbps\""), vec![4]);
        assert_eq!(technical_ids("bitrate:320000"), vec![1]);
        assert_eq!(technical_ids("bitrate:128"), vec![4]);
        assert_eq!(technical_ids("samplerate:>=96k"), vec![2]);
        assert_eq!(technical_ids("samplerate:44.1k"), vec![1, 3, 5]);
        assert_eq!(technical_ids("samplerate:48000hz"), vec![4]);
        assert!(parse_query("bitrate:fast").field_filters.is_empty());
    }

    #[test]
    fn ranges_expand_to_bounds() {
        assert_eq!(technical_ids("year:1970..1979"), vec![1, 3, 5]);
        assert_eq!(technical_ids("year:1980.."), vec![2, 4]);
        assert_eq!(technical_ids("year:..1975"), vec![1, 5]);
        assert_eq!(technical_ids("bitrate:128k..320k"), vec![1, 4]);
        assert_eq!(technical_ids("added:-30d.."), vec![1, 4]);
        assert_eq!(technical_ids("added:-1y..-6m"), vec![2]);
        assert!(technical_ids("year:1990..1980").is_empty());
        // Text fields never read `..` as a range.
        let q = parse_query("album:Wait..Now");
        assert_eq!(q.field_filters.len(), 1);
        assert_eq!(
            q.field_filters[0].value,
            FilterValue::Text("%Wait..Now%".to_string())
        );
    }

    /// Ids of the songs a genre query selects, over a fixed set of genres
    /// and the alias `Prog Rock` → `Progressive Rock`.
    fn genre_ids(query: &str, with_aliases: bool) -> Vec<i64> {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE songs (id INTEGER, genre TEXT)", [])
            .unwrap();
        conn.execute(
            "CREATE TABLE genre_aliases (alias_name TEXT, canonical_name TEXT)",
            [],
        )
        .unwrap();
        if with_aliases {
            conn.execute(
                "INSERT INTO genre_aliases VALUES ('Prog Rock', 'Progressive Rock')",
                [],
            )
            .unwrap();
        }
        let genres: [Option<&str>; 8] = [
            Some("Progressive Rock"),
            Some("Prog Rock"),
            Some("Rock; Prog Rock"),
            Some("Rock"),
            Some("Rock;Pop"),
            None,
            Some("Jazz"),
            Some("100% Rock_n_Roll"),
        ];
        for (i, genre) in genres.iter().enumerate() {
            conn.execute(
                "INSERT INTO songs VALUES (?1, ?2)",
                rusqlite::params![i as i64 + 1, genre],
            )
            .unwrap();
        }
        let mut parsed = parse_query(query);
        if parsed.has_genre_filter() {
            parsed.resolve_genre_aliases(&GenreAliases::load(&conn).unwrap());
        }
        let mut params: Vec<Box<dyn ToSql>> = Vec::new();
        let clauses: Vec<String> = parsed
            .field_filters
            .into_iter()
            .map(|f| f.push_clause(&mut params))
            .collect();
        let sql = format!(
            "SELECT id FROM songs WHERE {} ORDER BY id",
            clauses.join(" AND ")
        );
        let refs: Vec<&dyn ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let mut stmt = conn.prepare(&sql).unwrap();
        let rows = stmt.query_map(refs.as_slice(), |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn genre_filter_without_aliases_keeps_substring_semantics() {
        assert_eq!(genre_ids("genre:rock", false), vec![1, 2, 3, 4, 5, 8]);
        assert_eq!(genre_ids("genre:\"Prog Rock\"", false), vec![2, 3]);
    }

    #[test]
    fn genre_filter_reads_through_aliases() {
        // The canonical name and its alias select the same songs.
        let expected = vec![1, 2, 3];
        assert_eq!(genre_ids("genre:\"Progressive Rock\"", true), expected);
        assert_eq!(genre_ids("genre:\"Prog Rock\"", true), expected);
        assert_eq!(genre_ids("genre:\"prog rock\"", true), expected);
        // Without the alias the canonical name misses the alias-tagged songs.
        assert_eq!(genre_ids("genre:\"Progressive Rock\"", false), vec![1]);
        // A partial name is still a raw substring match, not an alias lookup.
        assert_eq!(genre_ids("genre:progress", true), vec![1]);
    }

    #[test]
    fn genre_equals_matches_whole_components() {
        // `=` is a component match: "Rock" is not "Prog Rock", but is one
        // value of "Rock; Prog Rock" and of "Rock;Pop".
        assert_eq!(genre_ids("genre:=Rock", true), vec![3, 4, 5]);
        assert_eq!(
            genre_ids("genre:=\"Progressive Rock\"", true),
            vec![1, 2, 3]
        );
        assert_eq!(genre_ids("genre:=\"Prog Rock\"", false), vec![2, 3]);
    }

    #[test]
    fn genre_not_equals_includes_songs_without_a_genre() {
        assert_eq!(
            genre_ids("genre:!=\"Progressive Rock\"", true),
            vec![4, 5, 6, 7, 8]
        );
        assert_eq!(
            genre_ids("genre:!=\"Progressive Rock\"", false),
            vec![2, 3, 4, 5, 6, 7, 8]
        );
    }

    #[test]
    fn genre_spellings_escape_like_wildcards() {
        // `_` and `%` in an exact value are literal, not wildcards.
        assert_eq!(genre_ids("genre:=\"100% Rock_n_Roll\"", true), vec![8]);
        assert!(genre_ids("genre:=\"100% Rock-n-Roll\"", true).is_empty());
    }

    #[test]
    fn genre_ordering_operators_stay_plain_text_comparisons() {
        let q = parse_query("genre:>=Rock");
        assert_eq!(q.field_filters[0].value, FilterValue::Text("Rock".into()));
        assert!(!q.has_genre_filter());
    }
}
