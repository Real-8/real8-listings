// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
// SPDX-License-Identifier: Apache-2.0

//! The listing query evaluator (`DESIGN.md` §4).
//!
//! The workspace filter panel sends an `FSQuery` shaped tree: a composite of
//! field filters combined with AND or OR. The evaluator compiles the tree
//! into a parameterised SQL `WHERE` clause over `listings.listing_index`.
//!
//! Only whitelisted fields are addressable; an unknown field is refused
//! rather than interpolated. Values are bound as parameters, never formatted
//! into the SQL text.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A field filter comparison operator.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Op {
    /// Equal.
    Equal,
    /// Strictly less than.
    LessThan,
    /// Less than or equal.
    LessThanOrEqual,
    /// Strictly greater than.
    GreaterThan,
    /// Greater than or equal.
    GreaterThanOrEqual,
}

impl Op {
    /// The SQL comparison operator.
    pub fn sql(self) -> &'static str {
        match self {
            Self::Equal => "=",
            Self::LessThan => "<",
            Self::LessThanOrEqual => "<=",
            Self::GreaterThan => ">",
            Self::GreaterThanOrEqual => ">=",
        }
    }
}

/// The field value type the filter carries.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    /// Text value.
    String,
    /// Boolean value.
    Boolean,
    /// Number value (double).
    Double,
    /// Timestamp value (ISO 8601 text).
    Timestamp,
    /// Affordability value (number).
    Affordability,
}

/// One field filter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ToSchema)]
pub struct FieldFilter {
    /// The field path (e.g. `price`, `bed`, `status`).
    pub path: String,
    /// The comparison operator.
    pub op: Op,
    /// The value type.
    #[serde(rename = "type")]
    pub value_type: ValueType,
    /// The value.
    pub val: serde_json::Value,
}

/// A composite filter: filters combined with AND or OR.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ToSchema)]
pub struct CompositeFilter {
    /// The child filters.
    pub filters: Vec<FieldFilter>,
    /// The combination operator (`AND` or `OR`).
    pub op: String,
}

/// The query body.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ToSchema)]
pub struct QueryBody {
    /// The collection identifier (ignored by the evaluator).
    #[serde(default)]
    pub collection_id: String,
    /// The composite filter.
    #[serde(default)]
    pub composit_filter: Option<CompositeFilter>,
    /// Row limit (default 100, clamped to 500).
    #[serde(default)]
    pub limit: Option<i64>,
    /// Result offset (default 0).
    #[serde(default)]
    pub offset: Option<i64>,
}

/// Where one field filter maps in `listings.listing_index`.
///
/// Returns the column name and whether the column is boolean (so the value
/// binds as a bool) or numeric (so the value binds as a number).
#[must_use]
pub fn field_column(path: &str) -> Option<(&'static str, FieldKind)> {
    let kind = match path {
        "price" => ("price", FieldKind::Number),
        "listPrice" => ("list_price", FieldKind::Number),
        "soldPrice" => ("sold_price", FieldKind::Number),
        "maintenance" => ("maintenance", FieldKind::Number),
        "tax" => ("tax", FieldKind::Number),
        "bed" => ("bedrooms", FieldKind::Integer),
        "bath" => ("bathrooms", FieldKind::Number),
        "dens" => ("dens", FieldKind::Integer),
        "dom" => ("dom", FieldKind::Integer),
        "car" => ("cars", FieldKind::Integer),
        "sqf" => ("living_area", FieldKind::Integer),
        "age" => ("age", FieldKind::Integer),
        "type" => ("property_type", FieldKind::Integer),
        "ownership" => ("ownership", FieldKind::Integer),
        "style" => ("style", FieldKind::Integer),
        "nesw" => ("facing", FieldKind::Integer),
        "basement" => ("basement", FieldKind::Integer),
        "status" => ("status", FieldKind::Text),
        "sale" => ("sale", FieldKind::Boolean),
        "address" => ("address", FieldKind::Text),
        "index" => ("listing_index", FieldKind::Text),
        "pool" => ("pool", FieldKind::Boolean),
        "ac" => ("air_conditioning", FieldKind::Boolean),
        "fireplace" => ("fireplace", FieldKind::Boolean),
        "garage" => ("garage", FieldKind::Boolean),
        "waterfront" => ("waterfront", FieldKind::Boolean),
        "balcony" => ("balcony", FieldKind::Boolean),
        "locker" => ("locker", FieldKind::Boolean),
        "pet" => ("pet", FieldKind::Boolean),
        "inclWater" => ("incl_water", FieldKind::Boolean),
        "inclHeat" => ("incl_heat", FieldKind::Boolean),
        "inclHydro" => ("incl_hydro", FieldKind::Boolean),
        "inclComEl" => ("incl_com_el", FieldKind::Boolean),
        "inclTax" => ("incl_tax", FieldKind::Boolean),
        "inclParking" => ("incl_parking", FieldKind::Boolean),
        "inclCAC" => ("incl_cac", FieldKind::Boolean),
        _ => return None,
    };
    Some(kind)
}

/// The kind of a whitelisted column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Text column.
    Text,
    /// Boolean column.
    Boolean,
    /// Integer column.
    Integer,
    /// Numeric (double) column.
    Number,
}

/// One compiled predicate: a whitelisted column, a SQL operator and the bound
/// value. The handler binds these through `QueryBuilder` so the placeholder
/// numbering is always owned by sqlx.
#[derive(Debug, Clone, PartialEq)]
pub struct Predicate {
    /// The whitelisted column name.
    pub column: &'static str,
    /// The SQL comparison operator.
    pub sql_op: &'static str,
    /// The bound value.
    pub bind: Bind,
}

/// A compiled filter: the composite operator plus the predicates in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Compiled {
    /// `AND` or `OR` between the predicates.
    pub joiner: &'static str,
    /// The predicates in order.
    pub predicates: Vec<Predicate>,
    /// True when the filter had no predicates (an unconditional match).
    pub unconditional: bool,
}

/// A bound value.
#[derive(Debug, Clone, PartialEq)]
pub enum Bind {
    /// A text value.
    Text(String),
    /// A numeric value.
    Number(f64),
    /// A boolean value.
    Boolean(bool),
}

/// Compile a composite filter into a predicate list.
///
/// An unknown field or an invalid operator combination returns an error
/// string naming the offending field.
///
/// # Errors
/// Returns a message naming the offending field when a path is not
/// whitelisted or a value does not match its declared type.
pub fn compile(filter: &CompositeFilter) -> Result<Compiled, String> {
    let joiner = match filter.op.to_ascii_uppercase().as_str() {
        "AND" => " AND ",
        "OR" => " OR ",
        "XOR" => return Err("unknown composite operator 'XOR'".into()),
        other => {
            if other.is_empty() {
                " AND "
            } else {
                return Err(format!("unknown composite operator '{other}'"));
            }
        }
    };
    if filter.filters.is_empty() {
        return Ok(Compiled {
            joiner,
            predicates: Vec::new(),
            unconditional: true,
        });
    }
    let mut predicates = Vec::with_capacity(filter.filters.len());
    for field in &filter.filters {
        let (column, kind) = field_column(&field.path)
            .ok_or_else(|| format!("field '{}' is not queryable", field.path))?;
        let bind = bind_value(&field.path, field.value_type, &field.val, kind)?;
        predicates.push(Predicate {
            column,
            sql_op: field.op.sql(),
            bind,
        });
    }
    Ok(Compiled {
        joiner,
        predicates,
        unconditional: false,
    })
}

/// Coerce a filter value into the bound type the column expects.
fn bind_value(
    path: &str,
    value_type: ValueType,
    value: &serde_json::Value,
    kind: FieldKind,
) -> Result<Bind, String> {
    match kind {
        FieldKind::Boolean => {
            let v = value
                .as_bool()
                .or_else(|| value.as_str().and_then(|s| s.parse::<bool>().ok()))
                .ok_or_else(|| format!("field '{path}' expects a boolean"))?;
            Ok(Bind::Boolean(v))
        }
        FieldKind::Text => {
            let v = value
                .as_str()
                .map(str::to_string)
                .or_else(|| value.as_i64().map(|n| n.to_string()))
                .ok_or_else(|| format!("field '{path}' expects text"))?;
            Ok(Bind::Text(v))
        }
        FieldKind::Integer | FieldKind::Number => {
            let v = match value_type {
                ValueType::Double | ValueType::Affordability | ValueType::String => {
                    value_number(value).ok_or_else(|| format!("field '{path}' expects a number"))?
                }
                ValueType::Boolean => {
                    return Err(format!("field '{path}' does not take a boolean"));
                }
                ValueType::Timestamp => value_number(value)
                    .ok_or_else(|| format!("field '{path}' expects a timestamp"))?,
            };
            Ok(Bind::Number(v))
        }
    }
}

fn value_number(value: &serde_json::Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|n| n as f64))
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(path: &str, op: Op, val: serde_json::Value) -> FieldFilter {
        FieldFilter {
            path: path.into(),
            op,
            value_type: ValueType::Double,
            val,
        }
    }

    #[test]
    fn a_composite_filter_compiles_to_parameterised_sql() {
        let filter = CompositeFilter {
            op: "AND".into(),
            filters: vec![
                field("price", Op::GreaterThanOrEqual, serde_json::json!(500000)),
                field("bed", Op::GreaterThanOrEqual, serde_json::json!(2)),
            ],
        };
        let compiled = compile(&filter).expect("compiles");
        assert_eq!(compiled.joiner, " AND ");
        assert_eq!(compiled.predicates.len(), 2);
        assert_eq!(compiled.predicates[0].column, "price");
        assert_eq!(compiled.predicates[0].sql_op, ">=");
        assert_eq!(compiled.predicates[0].bind, Bind::Number(500_000.0));
        assert_eq!(compiled.predicates[1].column, "bedrooms");
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let filter = CompositeFilter {
            op: "AND".into(),
            filters: vec![field("evil; DROP TABLE", Op::Equal, serde_json::json!(1))],
        };
        let error = compile(&filter).expect_err("refused");
        assert!(error.contains("not queryable"));
    }

    #[test]
    fn an_unknown_composite_operator_is_refused() {
        let filter = CompositeFilter {
            op: "XOR".into(),
            filters: vec![field("price", Op::Equal, serde_json::json!(1))],
        };
        assert!(compile(&filter).is_err());
    }

    #[test]
    fn the_joiner_matches_the_composite_operator() {
        let filter = CompositeFilter {
            op: "OR".into(),
            filters: vec![field("price", Op::LessThan, serde_json::json!(300000))],
        };
        let compiled = compile(&filter).expect("compiles");
        assert_eq!(compiled.joiner, " OR ");
        assert_eq!(compiled.predicates.len(), 1);
    }

    #[test]
    fn a_boolean_field_binds_a_bool() {
        let filter = CompositeFilter {
            op: "AND".into(),
            filters: vec![FieldFilter {
                path: "pool".into(),
                op: Op::Equal,
                value_type: ValueType::Boolean,
                val: serde_json::json!(true),
            }],
        };
        let compiled = compile(&filter).expect("compiles");
        assert_eq!(compiled.predicates[0].bind, Bind::Boolean(true));
    }

    #[test]
    fn an_empty_filter_compiles_to_true() {
        let filter = CompositeFilter {
            op: "AND".into(),
            filters: vec![],
        };
        let compiled = compile(&filter).expect("compiles");
        assert!(compiled.unconditional);
        assert!(compiled.predicates.is_empty());
    }
}
