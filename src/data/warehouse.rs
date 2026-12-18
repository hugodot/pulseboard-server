//! The warehouse seam.
//!
//! Every metric reads the warehouse through [`Warehouse`] and nothing else.
//! Today there is one implementation, the example data in
//! [`crate::data::fixture`]. A real Upcroft connection is a second
//! implementation of this trait: the metrics and screens do not change.
//!
//! The SQL the metrics send is plain: unqualified Upcroft table names, `?1`
//! style parameters, no date arithmetic. Every time boundary is worked out in
//! Rust and passed in. An implementation is free to rewrite table names for
//! its own schema layout.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use chrono::{DateTime, Utc};

use crate::db::shops::Shop;
use crate::error::{Error, Result};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// A value bound to a query.
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    Text(String),
    Int(i64),
    // A point in time. The example warehouse stores times as UTC text
    // (`2026-12-09T19:30:00Z`) and compares them as text.
    Time(DateTime<Utc>),
}

impl From<DateTime<Utc>> for Param {
    fn from(t: DateTime<Utc>) -> Self {
        Param::Time(t)
    }
}

// A value in a result row.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
}

// One result row. Columns are read by name.
#[derive(Clone, Debug)]
pub struct Row {
    columns: Arc<HashMap<String, usize>>,
    values: Vec<Value>,
}

impl Row {
    pub fn new(columns: Arc<HashMap<String, usize>>, values: Vec<Value>) -> Self {
        Self { columns, values }
    }

    fn value(&self, column: &str) -> Result<&Value> {
        self.columns
            .get(column)
            .map(|&i| &self.values[i])
            .ok_or_else(|| Error::Upstream(format!("the warehouse result has no column {column}")))
    }

    // An integer. Whole-number reals are accepted, as SUM can return them.
    pub fn int(&self, column: &str) -> Result<i64> {
        match self.value(column)? {
            Value::Int(v) => Ok(*v),
            Value::Real(v) if v.fract() == 0.0 => Ok(*v as i64),
            Value::Null => Ok(0),
            other => Err(Error::Upstream(format!(
                "{column} is not a whole number: {other:?}"
            ))),
        }
    }

    pub fn opt_int(&self, column: &str) -> Result<Option<i64>> {
        match self.value(column)? {
            Value::Null => Ok(None),
            _ => self.int(column).map(Some),
        }
    }

    // Money: a decimal amount in the shop's currency, returned in cents.
    pub fn cents(&self, column: &str) -> Result<i64> {
        match self.value(column)? {
            Value::Int(v) => Ok(v * 100),
            Value::Real(v) => Ok((v * 100.0).round() as i64),
            Value::Null => Ok(0),
            Value::Text(t) => t
                .parse::<f64>()
                .map(|v| (v * 100.0).round() as i64)
                .map_err(|_| Error::Upstream(format!("{column} is not an amount: {t}"))),
        }
    }

    pub fn text(&self, column: &str) -> Result<String> {
        match self.value(column)? {
            Value::Text(t) => Ok(t.clone()),
            Value::Null => Ok(String::new()),
            Value::Int(v) => Ok(v.to_string()),
            Value::Real(v) => Ok(v.to_string()),
        }
    }

    pub fn opt_text(&self, column: &str) -> Result<Option<String>> {
        match self.value(column)? {
            Value::Null => Ok(None),
            _ => self.text(column).map(Some),
        }
    }

    // A true/false column. Warehouses store these as booleans or 0/1.
    pub fn flag(&self, column: &str) -> Result<bool> {
        match self.value(column)? {
            Value::Int(v) => Ok(*v != 0),
            Value::Null => Ok(false),
            Value::Text(t) => Ok(t == "true" || t == "1"),
            Value::Real(v) => Ok(*v != 0.0),
        }
    }

    pub fn time(&self, column: &str) -> Result<DateTime<Utc>> {
        self.opt_time(column)?
            .ok_or_else(|| Error::Upstream(format!("{column} is empty where a time was expected")))
    }

    pub fn opt_time(&self, column: &str) -> Result<Option<DateTime<Utc>>> {
        match self.value(column)? {
            Value::Null => Ok(None),
            Value::Text(t) => DateTime::parse_from_rfc3339(t)
                .map(|d| Some(d.with_timezone(&Utc)))
                .map_err(|_| Error::Upstream(format!("{column} is not a time: {t}"))),
            other => Err(Error::Upstream(format!(
                "{column} is not a time: {other:?}"
            ))),
        }
    }
}

pub trait Warehouse: Send + Sync {
    // Run one fixed query for a shop.
    fn query<'a>(&'a self, shop: &'a Shop, sql: &'a str, params: &'a [Param]) -> BoxFuture<'a, Result<Vec<Row>>>;

    // When the shop's data was last rebuilt. This is the "now" every metric
    // is worked out for, and the UPDATED time in the footer.
    fn last_build_time<'a>(&'a self, shop: &'a Shop) -> BoxFuture<'a, Result<DateTime<Utc>>>;

    // True for example data. `/admin` and `status` then say so, and the
    // numbers never count as too old. The screens themselves do not say.
    fn is_example(&self) -> bool {
        false
    }
}
