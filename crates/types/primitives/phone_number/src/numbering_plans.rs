//! Whether a number falls in a range its country assigns, decided the way the
//! web app's phone field decides it: libphonenumber-js's
//! `parsePhoneNumberFromString('+<digits>').isValid()`, ported over the same
//! `metadata.min.json` the field loads (copied from the libphonenumber-js
//! version in `bun.lock`, recorded in this crate's `Cargo.toml`). Each step
//! names the libphonenumber-js function it follows.
//!
//! Min metadata carries number-type patterns only for regions that share a
//! calling code without leading digits to tell them apart; every other region
//! is checked against its overall pattern alone.

use regex::{Captures, Regex};
use serde_json::Value;
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::{LazyLock, OnceLock};

#[cfg(test)]
mod test;

const METADATA: &str = include_str!("../metadata.min.json");

/// `MAX_LENGTH_COUNTRY_CODE`.
const MAX_CALLING_CODE_DIGITS: usize = 3;
/// `MIN_LENGTH_FOR_NSN` to `MAX_LENGTH_FOR_NSN`.
const NATIONAL_DIGITS: RangeInclusive<usize> = 2..=17;

/// Positions in a region's metadata array (format version 4).
const NATIONAL_NUMBER_PATTERN: usize = 2;
const POSSIBLE_LENGTHS: usize = 3;
const NATIONAL_PREFIX: usize = 5;
const NATIONAL_PREFIX_FOR_PARSING: usize = 7;
const NATIONAL_PREFIX_TRANSFORM_RULE: usize = 8;
const LEADING_DIGITS: usize = 10;
const TYPES: usize = 11;

static PLANS: LazyLock<Option<NumberingPlans>> = LazyLock::new(|| NumberingPlans::load(METADATA));

/// Whether `+<digits>` is a valid number by the field's rule.
pub(crate) fn is_valid(digits: &str) -> bool {
    PLANS.as_ref().is_some_and(|plans| plans.is_valid(digits))
}

/// A pattern compiled on first use: most regions are never consulted.
struct Pattern {
    source: String,
    compiled: OnceLock<Option<Regex>>,
}

impl Pattern {
    fn new(source: String) -> Self {
        Self {
            source,
            compiled: OnceLock::new(),
        }
    }

    fn regex(&self) -> Option<&Regex> {
        self.compiled
            .get_or_init(|| Regex::new(&self.source).ok())
            .as_ref()
    }

    /// `matchesEntirely`, for a pattern built by [`whole`].
    fn matches(&self, text: &str) -> bool {
        self.regex().is_some_and(|regex| regex.is_match(text))
    }

    /// `text.search(pattern) === 0`.
    fn first_match_at_start(&self, text: &str) -> bool {
        self.regex()
            .and_then(|regex| regex.find(text))
            .is_some_and(|found| found.start() == 0)
    }
}

fn whole(pattern: &str) -> Pattern {
    Pattern::new(format!("^(?:{pattern})$"))
}

/// One type's pattern, `None` when empty; `None` lengths fall back to the
/// region's.
struct NumberType {
    pattern: Option<Pattern>,
    possible_lengths: Option<Vec<usize>>,
}

/// One region's (or non-geographic calling code's) numbering plan.
struct Plan {
    national_number: Pattern,
    possible_lengths: Option<Vec<usize>>,
    prefix_for_parsing: Option<Pattern>,
    prefix_transform_rule: Option<String>,
    leading_digits: Option<Pattern>,
    /// `None` when the metadata has no type patterns for the region.
    types: Option<Vec<Option<NumberType>>>,
}

/// `checkNumberLength`'s outcomes that matter here.
#[derive(Debug, PartialEq, Eq)]
enum Length {
    Possible,
    TooShort,
    TooLong,
    Invalid,
}

impl Plan {
    fn parse(entry: &Value) -> Option<Self> {
        let entry = entry.as_array()?;
        let text = |index: usize| {
            entry
                .get(index)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
        };
        let prefix_for_parsing =
            text(NATIONAL_PREFIX_FOR_PARSING).or_else(|| text(NATIONAL_PREFIX));
        let types = entry
            .get(TYPES)
            .and_then(Value::as_array)
            .filter(|types| !types.is_empty())
            .map(|types| types.iter().map(NumberType::parse).collect());
        Some(Self {
            national_number: whole(text(NATIONAL_NUMBER_PATTERN)?),
            possible_lengths: lengths(entry.get(POSSIBLE_LENGTHS)),
            prefix_for_parsing: prefix_for_parsing
                .map(|prefix| Pattern::new(format!("^(?:{prefix})"))),
            prefix_transform_rule: text(NATIONAL_PREFIX_TRANSFORM_RULE).map(str::to_owned),
            leading_digits: text(LEADING_DIGITS).map(|digits| Pattern::new(digits.to_owned())),
            types,
        })
    }

    /// `getNumberType(...) !== undefined`: the overall pattern and any type.
    fn has_number_type(&self, national: &str) -> bool {
        self.national_number.matches(national)
            && self
                .types
                .iter()
                .flatten()
                .flatten()
                .any(|kind| self.is_number_type(national, kind))
    }

    /// `isNumberTypeEqualTo`.
    fn is_number_type(&self, national: &str, kind: &NumberType) -> bool {
        let Some(pattern) = &kind.pattern else {
            return false;
        };
        let lengths = kind
            .possible_lengths
            .as_ref()
            .or(self.possible_lengths.as_ref());
        if lengths.is_some_and(|lengths| !lengths.contains(&national.len())) {
            return false;
        }
        pattern.matches(national)
    }

    /// `checkNumberLength` without a type.
    fn check_length(&self, national: &str) -> Length {
        let Some(lengths) = &self.possible_lengths else {
            return Length::Possible;
        };
        let length = national.len();
        match (lengths.first(), lengths.last()) {
            (Some(&minimum), _) if minimum == length => Length::Possible,
            (Some(&minimum), _) if minimum > length => Length::TooShort,
            (_, Some(&maximum)) if maximum < length => Length::TooLong,
            _ if lengths.iter().skip(1).any(|&possible| possible == length) => Length::Possible,
            _ => Length::Invalid,
        }
    }

    /// `extractNationalNumberFromPossiblyIncompleteNumber`: the number
    /// without a leading national prefix, or `None` when it has none.
    fn strip_national_prefix(&self, number: &str) -> Option<String> {
        let captures = self
            .prefix_for_parsing
            .as_ref()?
            .regex()?
            .captures(number)?;
        let matched = captures.get(0)?;
        let groups = captures.len() - 1;
        let has_groups = groups > 0
            && captures
                .get(groups)
                .is_some_and(|group| !group.as_str().is_empty());
        let rest = number.get(matched.end()..)?;
        match &self.prefix_transform_rule {
            Some(rule) if has_groups => Some(format!("{}{rest}", expand(rule, &captures))),
            _ => Some(rest.to_owned()),
        }
    }
}

impl NumberType {
    fn parse(entry: &Value) -> Option<Self> {
        let entry = entry.as_array()?;
        Some(Self {
            pattern: entry
                .first()
                .and_then(Value::as_str)
                .filter(|pattern| !pattern.is_empty())
                .map(whole),
            possible_lengths: lengths(entry.get(1)),
        })
    }
}

/// A transform rule's `$n` references, as `String.prototype.replace` reads
/// them; every rule in the metadata is digits then one `$n`.
fn expand(rule: &str, captures: &Captures<'_>) -> String {
    let mut out = String::new();
    let mut chars = rule.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek().and_then(|next| next.to_digit(10))) {
            ('$', Some(group)) => {
                chars.next();
                out.push_str(
                    captures
                        .get(group as usize)
                        .map_or("", |found| found.as_str()),
                );
            }
            _ => out.push(c),
        }
    }
    out
}

/// A lengths array; any array counts, as in the JavaScript, even an empty one.
fn lengths(value: Option<&Value>) -> Option<Vec<usize>> {
    value?.as_array().map(|lengths| {
        lengths
            .iter()
            .filter_map(Value::as_u64)
            .filter_map(|length| usize::try_from(length).ok())
            .collect()
    })
}

struct NumberingPlans {
    /// Calling code to its regions, main region first.
    calling_codes: HashMap<String, Vec<String>>,
    regions: HashMap<String, Plan>,
    /// Plans of calling codes without a region, such as `+800`.
    non_geographic: HashMap<String, Plan>,
}

impl NumberingPlans {
    fn load(json: &str) -> Option<Self> {
        let metadata: Value = serde_json::from_str(json).ok()?;
        let calling_codes = metadata
            .get("country_calling_codes")?
            .as_object()?
            .iter()
            .map(|(code, regions)| {
                let regions = regions
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                (code.clone(), regions)
            })
            .collect();
        let plans = |key: &str| -> Option<HashMap<String, Plan>> {
            metadata
                .get(key)?
                .as_object()?
                .iter()
                .map(|(id, entry)| Some((id.clone(), Plan::parse(entry)?)))
                .collect()
        };
        Some(Self {
            calling_codes,
            regions: plans("countries")?,
            non_geographic: plans("nonGeographic")?,
        })
    }

    /// `getCountryCodesForCallingCode`.
    fn regions_for(&self, code: &str) -> Option<&[String]> {
        self.calling_codes
            .get(code)
            .filter(|regions| !(regions.len() == 1 && regions[0].len() == 3))
            .map(Vec::as_slice)
    }

    /// `selectNumberingPlan(callingCode)`: the main region's plan.
    fn plan_for_code(&self, code: &str) -> Option<&Plan> {
        match self.regions_for(code).and_then(<[String]>::first) {
            Some(region) => self.regions.get(region),
            None => self.non_geographic.get(code),
        }
    }

    /// `getCountryByCallingCode`.
    fn region_for<'a>(&'a self, code: &str, national: &str) -> Option<&'a str> {
        let regions = self.regions_for(code)?;
        if let [only] = regions {
            return Some(only);
        }
        regions
            .iter()
            .find(|region| {
                let Some(plan) = self.regions.get(region.as_str()) else {
                    return false;
                };
                match &plan.leading_digits {
                    Some(leading) => !national.is_empty() && leading.first_match_at_start(national),
                    None => plan.has_number_type(national),
                }
            })
            .map(String::as_str)
    }

    /// `extractNationalNumber`.
    fn national_number(&self, number: &str, code: &str, plan: &Plan) -> String {
        let Some(stripped) = plan.strip_national_prefix(number) else {
            return number.to_owned();
        };
        if stripped == number {
            return stripped;
        }
        if plan.national_number.matches(number) && !plan.national_number.matches(&stripped) {
            return number.to_owned();
        }
        if plan.possible_lengths.is_some() {
            let length_plan = self
                .region_for(code, &stripped)
                .and_then(|region| self.regions.get(region))
                .unwrap_or(plan);
            if matches!(
                length_plan.check_length(&stripped),
                Length::TooShort | Length::Invalid
            ) {
                return number.to_owned();
            }
        }
        stripped
    }

    /// `parsePhoneNumberFromString('+' + digits)?.isValid()`.
    fn is_valid(&self, digits: &str) -> bool {
        if digits.starts_with('0') {
            return false;
        }
        let Some((code, number)) = (1..=MAX_CALLING_CODE_DIGITS)
            .filter_map(|split| Some((digits.get(..split)?, digits.get(split..)?)))
            .find(|(code, _)| {
                self.regions_for(code).is_some() || self.non_geographic.contains_key(*code)
            })
        else {
            return false;
        };
        let Some(main) = self.plan_for_code(code) else {
            return false;
        };
        if number.is_empty() {
            return false;
        }
        let national = self.national_number(number, code, main);
        if !NATIONAL_DIGITS.contains(&national.len()) {
            return false;
        }
        let plan = match self.region_for(code, &national) {
            Some(region) => self.regions.get(region),
            None => Some(main),
        };
        plan.is_some_and(|plan| match plan.types {
            Some(_) => plan.has_number_type(&national),
            None => plan.national_number.matches(&national),
        })
    }
}
