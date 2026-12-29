//! Lipogram runtime: dynamic values and built-in operations exposed to
//! compiled code through a C ABI.
//!
//! Ownership model
//! ---------------
//! Generated code represents values as `%Value = { i8 tag, i64 payload }`.
//! For scalar values (Int, Decimal, Bool, None) the payload is immediate.
//! String literals use `Tag::StaticString` and point at module-level constant
//! bytes that are never freed. Heap values (String, List, Dict, Set, Tuple,
//! File) point to reference-counted Rust allocations.
//!
//! Every `%Value` owned by generated code carries one reference to its heap
//! payload. Copying a `%Value` requires `lip_retain_from_struct`; destroying
//! one requires `lip_release_from_struct`. `*mut Value` wrappers passed to
//! runtime functions are borrowed for the duration of the call; returned
//! wrappers transfer ownership of their payload reference to the caller.
//! `lip_release` only frees the wrapper box, never the payload.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::raw::{c_char, c_double, c_int};

#[repr(u8)]
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Tag {
    Int = 0,
    Decimal = 1,
    Bool = 2,
    None = 3,
    String = 4,
    List = 5,
    Dict = 6,
    Set = 7,
    Tuple = 8,
    StaticString = 9,
    File = 10,
    /// Sentinel used by generated code for a local/global that has not been
    /// assigned yet. Reading one either falls back to an enclosing global or
    /// reports an undefined-variable error, matching the reference env model.
    Unset = 11,
}

impl Tag {
    fn from_int(v: c_int) -> Tag {
        match v {
            0 => Tag::Int,
            1 => Tag::Decimal,
            2 => Tag::Bool,
            3 => Tag::None,
            4 => Tag::String,
            5 => Tag::List,
            6 => Tag::Dict,
            7 => Tag::Set,
            8 => Tag::Tuple,
            9 => Tag::StaticString,
            10 => Tag::File,
            11 => Tag::Unset,
            _ => Tag::None,
        }
    }

    fn type_name(self) -> &'static str {
        match self {
            Tag::Int => "int",
            Tag::Decimal => "float",
            Tag::Bool => "bool",
            Tag::None => "NoneType",
            Tag::String | Tag::StaticString => "str",
            Tag::List => "list",
            Tag::Dict => "dict",
            Tag::Set => "set",
            Tag::Tuple => "tuple",
            Tag::File => "file",
            Tag::Unset => "undefined",
        }
    }
}

/// Runtime value wrapper. Passed across the C ABI as `*mut Value`. Inputs are
/// borrowed; outputs transfer one reference to their heap payload.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Value {
    pub tag: Tag,
    pub payload: u64,
}

// ---- Heap payloads ----

struct HeapStr {
    rc: usize,
    s: String,
}

struct HeapList {
    rc: usize,
    items: Vec<Value>,
}

struct HeapDict {
    rc: usize,
    pairs: Vec<(Value, Value)>,
}

struct HeapSet {
    rc: usize,
    items: Vec<Value>,
}

struct HeapTuple {
    rc: usize,
    items: Vec<Value>,
}

struct HeapFile {
    rc: usize,
    file: Option<File>,
}

fn fail(msg: &str) -> ! {
    eprintln!("shakespeare: runtime error: {msg}");
    std::process::exit(1);
}

// ---- Value helpers ----

impl Value {
    fn int(n: i64) -> Self {
        Value {
            tag: Tag::Int,
            payload: n as u64,
        }
    }
    fn decimal(d: f64) -> Self {
        Value {
            tag: Tag::Decimal,
            payload: d.to_bits(),
        }
    }
    fn boolean(b: bool) -> Self {
        Value {
            tag: Tag::Bool,
            payload: u64::from(b),
        }
    }
    fn none() -> Self {
        Value {
            tag: Tag::None,
            payload: 0,
        }
    }

    fn as_i64(&self) -> i64 {
        self.payload as i64
    }
    fn as_f64(&self) -> f64 {
        f64::from_bits(self.payload)
    }
    fn as_bool(&self) -> bool {
        self.payload != 0
    }

    /// Create a new owned reference to this value's payload.
    fn clone_ref(&self) -> Value {
        retain_tag_payload(self.tag, self.payload);
        Value {
            tag: self.tag,
            payload: self.payload,
        }
    }
}

fn retain_tag_payload(tag: Tag, payload: u64) {
    if payload == 0 {
        return;
    }
    unsafe {
        match tag {
            Tag::String => (*(payload as *mut HeapStr)).rc += 1,
            Tag::List => (*(payload as *mut HeapList)).rc += 1,
            Tag::Dict => (*(payload as *mut HeapDict)).rc += 1,
            Tag::Set => (*(payload as *mut HeapSet)).rc += 1,
            Tag::Tuple => (*(payload as *mut HeapTuple)).rc += 1,
            Tag::File => (*(payload as *mut HeapFile)).rc += 1,
            _ => {}
        }
    }
}

fn release_tag_payload(tag: Tag, payload: u64) {
    if payload == 0 {
        return;
    }
    unsafe {
        let drop_box = match tag {
            Tag::String => {
                let obj = &mut *(payload as *mut HeapStr);
                if obj.rc == 0 {
                    fail("internal error: double free of string");
                }
                obj.rc -= 1;
                obj.rc == 0
            }
            Tag::List => {
                let obj = &mut *(payload as *mut HeapList);
                if obj.rc == 0 {
                    fail("internal error: double free of list");
                }
                obj.rc -= 1;
                obj.rc == 0
            }
            Tag::Dict => {
                let obj = &mut *(payload as *mut HeapDict);
                if obj.rc == 0 {
                    fail("internal error: double free of dict");
                }
                obj.rc -= 1;
                obj.rc == 0
            }
            Tag::Set => {
                let obj = &mut *(payload as *mut HeapSet);
                if obj.rc == 0 {
                    fail("internal error: double free of set");
                }
                obj.rc -= 1;
                obj.rc == 0
            }
            Tag::Tuple => {
                let obj = &mut *(payload as *mut HeapTuple);
                if obj.rc == 0 {
                    fail("internal error: double free of tuple");
                }
                obj.rc -= 1;
                obj.rc == 0
            }
            Tag::File => {
                let obj = &mut *(payload as *mut HeapFile);
                if obj.rc == 0 {
                    fail("internal error: double free of file");
                }
                obj.rc -= 1;
                obj.rc == 0
            }
            _ => false,
        };
        if !drop_box {
            return;
        }
        match tag {
            Tag::String => {
                drop(Box::from_raw(payload as *mut HeapStr));
            }
            Tag::List => {
                let boxed = Box::from_raw(payload as *mut HeapList);
                for item in &boxed.items {
                    release_tag_payload(item.tag, item.payload);
                }
                drop(boxed);
            }
            Tag::Dict => {
                let boxed = Box::from_raw(payload as *mut HeapDict);
                for (k, v) in &boxed.pairs {
                    release_tag_payload(k.tag, k.payload);
                    release_tag_payload(v.tag, v.payload);
                }
                drop(boxed);
            }
            Tag::Set => {
                let boxed = Box::from_raw(payload as *mut HeapSet);
                for item in &boxed.items {
                    release_tag_payload(item.tag, item.payload);
                }
                drop(boxed);
            }
            Tag::Tuple => {
                let boxed = Box::from_raw(payload as *mut HeapTuple);
                for item in &boxed.items {
                    release_tag_payload(item.tag, item.payload);
                }
                drop(boxed);
            }
            Tag::File => {
                drop(Box::from_raw(payload as *mut HeapFile));
            }
            _ => {}
        }
    }
}

fn alloc_str(s: String) -> Value {
    Value {
        tag: Tag::String,
        payload: Box::into_raw(Box::new(HeapStr { rc: 1, s })) as u64,
    }
}

fn alloc_list(items: Vec<Value>) -> Value {
    Value {
        tag: Tag::List,
        payload: Box::into_raw(Box::new(HeapList { rc: 1, items })) as u64,
    }
}

fn alloc_dict(pairs: Vec<(Value, Value)>) -> Value {
    Value {
        tag: Tag::Dict,
        payload: Box::into_raw(Box::new(HeapDict { rc: 1, pairs })) as u64,
    }
}

fn alloc_set(items: Vec<Value>) -> Value {
    Value {
        tag: Tag::Set,
        payload: Box::into_raw(Box::new(HeapSet { rc: 1, items })) as u64,
    }
}

fn alloc_tuple(items: Vec<Value>) -> Value {
    Value {
        tag: Tag::Tuple,
        payload: Box::into_raw(Box::new(HeapTuple { rc: 1, items })) as u64,
    }
}

fn alloc_file(f: File) -> Value {
    Value {
        tag: Tag::File,
        payload: Box::into_raw(Box::new(HeapFile {
            rc: 1,
            file: Some(f),
        })) as u64,
    }
}

unsafe fn str_ref<'a>(v: &Value) -> &'a str {
    match v.tag {
        Tag::String => &(*(v.payload as *const HeapStr)).s,
        Tag::StaticString => {
            if v.payload == 0 {
                ""
            } else {
                std::ffi::CStr::from_ptr(v.payload as *const c_char)
                    .to_str()
                    .unwrap_or("")
            }
        }
        _ => "",
    }
}

unsafe fn list_ref<'a>(v: &Value) -> &'a Vec<Value> {
    &(*(v.payload as *const HeapList)).items
}

unsafe fn list_mut<'a>(v: &Value) -> &'a mut Vec<Value> {
    &mut (*(v.payload as *mut HeapList)).items
}

unsafe fn dict_ref<'a>(v: &Value) -> &'a Vec<(Value, Value)> {
    &(*(v.payload as *const HeapDict)).pairs
}

unsafe fn dict_mut<'a>(v: &Value) -> &'a mut Vec<(Value, Value)> {
    &mut (*(v.payload as *mut HeapDict)).pairs
}

unsafe fn set_ref<'a>(v: &Value) -> &'a Vec<Value> {
    &(*(v.payload as *const HeapSet)).items
}

unsafe fn set_mut<'a>(v: &Value) -> &'a mut Vec<Value> {
    &mut (*(v.payload as *mut HeapSet)).items
}

unsafe fn tuple_ref<'a>(v: &Value) -> &'a Vec<Value> {
    &(*(v.payload as *const HeapTuple)).items
}

// ---- Formatting ----

fn fmt_decimal(d: f64) -> String {
    if d.is_nan() {
        return "nan".to_string();
    }
    if d.is_infinite() {
        return if d.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    let s = format!("{}", d);
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{}.0", s)
    }
}

fn repr_str(s: &str) -> String {
    let use_single = !s.contains('\'') || s.contains('"');
    let quote = if use_single { '\'' } else { '"' };
    let mut out = String::new();
    out.push(quote);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn fmt_value(v: &Value, nested: bool) -> String {
    fmt_value_cycle(v, nested, &mut HashSet::new())
}

fn fmt_value_cycle(v: &Value, nested: bool, seen: &mut HashSet<(u8, u64)>) -> String {
    match v.tag {
        Tag::Int => format!("{}", v.as_i64()),
        Tag::Decimal => fmt_decimal(v.as_f64()),
        Tag::Bool => {
            let word = if v.as_bool() { "true" } else { "false" };
            if nested {
                // Python-style repr inside containers uses True/False.
                let mut s = word.to_string();
                s[..1].make_ascii_uppercase();
                s
            } else {
                word.to_string()
            }
        }
        Tag::None => {
            if nested {
                "None".to_string()
            } else {
                "none".to_string()
            }
        }
        Tag::String | Tag::StaticString => {
            let s = unsafe { str_ref(v) };
            if nested {
                repr_str(s)
            } else {
                s.to_string()
            }
        }
        Tag::List => {
            let key = (v.tag as u8, v.payload);
            if !seen.insert(key) {
                return "[...]".to_string();
            }
            let items = unsafe { list_ref(v) };
            let parts: Vec<String> = items
                .iter()
                .map(|x| fmt_value_cycle(x, true, seen))
                .collect();
            seen.remove(&key);
            format!("[{}]", parts.join(", "))
        }
        Tag::Tuple => {
            let key = (v.tag as u8, v.payload);
            if !seen.insert(key) {
                return "(...)".to_string();
            }
            let items = unsafe { tuple_ref(v) };
            let parts: Vec<String> = items
                .iter()
                .map(|x| fmt_value_cycle(x, true, seen))
                .collect();
            seen.remove(&key);
            if parts.len() == 1 {
                format!("({},)", parts[0])
            } else {
                format!("({})", parts.join(", "))
            }
        }
        Tag::Set => {
            let key = (v.tag as u8, v.payload);
            if !seen.insert(key) {
                return "{...}".to_string();
            }
            let items = unsafe { set_ref(v) };
            if items.is_empty() {
                seen.remove(&key);
                "set()".to_string()
            } else {
                let parts: Vec<String> = items
                    .iter()
                    .map(|x| fmt_value_cycle(x, true, seen))
                    .collect();
                seen.remove(&key);
                format!("{{{}}}", parts.join(", "))
            }
        }
        Tag::Dict => {
            let key = (v.tag as u8, v.payload);
            if !seen.insert(key) {
                return "{...}".to_string();
            }
            let pairs = unsafe { dict_ref(v) };
            let parts: Vec<String> = pairs
                .iter()
                .map(|(k, val)| {
                    format!(
                        "{}: {}",
                        fmt_value_cycle(k, true, seen),
                        fmt_value_cycle(val, true, seen)
                    )
                })
                .collect();
            seen.remove(&key);
            format!("{{{}}}", parts.join(", "))
        }
        Tag::File => "<file>".to_string(),
        Tag::Unset => "undefined".to_string(),
    }
}

fn is_truthy(v: &Value) -> bool {
    match v.tag {
        Tag::Int => v.as_i64() != 0,
        Tag::Decimal => v.as_f64() != 0.0,
        Tag::Bool => v.as_bool(),
        Tag::None => false,
        Tag::String | Tag::StaticString => !unsafe { str_ref(v) }.is_empty(),
        Tag::List => !unsafe { list_ref(v) }.is_empty(),
        Tag::Tuple => !unsafe { tuple_ref(v) }.is_empty(),
        Tag::Set => !unsafe { set_ref(v) }.is_empty(),
        Tag::Dict => !unsafe { dict_ref(v) }.is_empty(),
        Tag::File => true,
        Tag::Unset => false,
    }
}

// ---- Deep equality ----

fn deep_eq(a: &Value, b: &Value, depth: usize) -> bool {
    if depth > 512 {
        return false;
    }
    // Identical heap/static payloads are reflexively equal. This also makes
    // equality on self-referential containers terminate immediately.
    if a.tag == b.tag
        && a.payload == b.payload
        && matches!(
            a.tag,
            Tag::String
                | Tag::StaticString
                | Tag::List
                | Tag::Dict
                | Tag::Set
                | Tag::Tuple
                | Tag::File
        )
    {
        return true;
    }
    match (a.tag, b.tag) {
        (Tag::Int, Tag::Int) => a.as_i64() == b.as_i64(),
        (Tag::Decimal, Tag::Decimal) => a.as_f64() == b.as_f64(),
        (Tag::Int, Tag::Decimal) => a.as_i64() as f64 == b.as_f64(),
        (Tag::Decimal, Tag::Int) => a.as_f64() == b.as_i64() as f64,
        (Tag::Bool, Tag::Bool) => a.as_bool() == b.as_bool(),
        (Tag::Bool, Tag::Int) => (a.as_bool() as i64) == b.as_i64(),
        (Tag::Int, Tag::Bool) => a.as_i64() == (b.as_bool() as i64),
        (Tag::Bool, Tag::Decimal) | (Tag::Decimal, Tag::Bool) => {
            let (bval, dval) = if a.tag == Tag::Bool {
                (a.as_bool(), b.as_f64())
            } else {
                (b.as_bool(), a.as_f64())
            };
            (if bval { 1.0 } else { 0.0 }) == dval
        }
        (Tag::None, Tag::None) => true,
        (Tag::String, Tag::String)
        | (Tag::String, Tag::StaticString)
        | (Tag::StaticString, Tag::String)
        | (Tag::StaticString, Tag::StaticString) => unsafe { str_ref(a) == str_ref(b) },
        (Tag::List, Tag::List) => {
            let va = unsafe { list_ref(a) };
            let vb = unsafe { list_ref(b) };
            va.len() == vb.len()
                && va
                    .iter()
                    .zip(vb.iter())
                    .all(|(x, y)| deep_eq(x, y, depth + 1))
        }
        (Tag::Tuple, Tag::Tuple) => {
            let va = unsafe { tuple_ref(a) };
            let vb = unsafe { tuple_ref(b) };
            va.len() == vb.len()
                && va
                    .iter()
                    .zip(vb.iter())
                    .all(|(x, y)| deep_eq(x, y, depth + 1))
        }
        (Tag::Set, Tag::Set) => {
            let va = unsafe { set_ref(a) };
            let vb = unsafe { set_ref(b) };
            va.len() == vb.len()
                && va
                    .iter()
                    .all(|x| vb.iter().any(|y| deep_eq(x, y, depth + 1)))
        }
        (Tag::Dict, Tag::Dict) => {
            let va = unsafe { dict_ref(a) };
            let vb = unsafe { dict_ref(b) };
            va.len() == vb.len()
                && va.iter().all(|(k, v)| {
                    vb.iter()
                        .any(|(k2, v2)| deep_eq(k, k2, depth + 1) && deep_eq(v, v2, depth + 1))
                })
        }
        _ => false,
    }
}

fn unordered_eq_mixed(a: &Value, b: &Value) -> bool {
    deep_eq(a, b, 0)
}

// ---- C ABI: construction and wrappers ----

fn wrap(v: Value) -> *mut Value {
    Box::into_raw(Box::new(v))
}

#[no_mangle]
pub extern "C" fn lip_value_int(n: i64) -> *mut Value {
    wrap(Value::int(n))
}

#[no_mangle]
pub extern "C" fn lip_value_decimal(d: c_double) -> *mut Value {
    wrap(Value::decimal(d))
}

#[no_mangle]
pub extern "C" fn lip_value_bool(b: c_int) -> *mut Value {
    wrap(Value::boolean(b != 0))
}

#[no_mangle]
pub extern "C" fn lip_value_none() -> *mut Value {
    wrap(Value::none())
}

/// Create a borrowed wrapper from a `%Value` struct.
#[no_mangle]
pub extern "C" fn lip_value_from_struct(tag: c_int, payload: i64) -> *mut Value {
    wrap(Value {
        tag: Tag::from_int(tag),
        payload: payload as u64,
    })
}

/// Free a runtime wrapper without touching the payload.
#[no_mangle]
pub extern "C" fn lip_release(v: *mut Value) {
    if !v.is_null() {
        unsafe {
            drop(Box::from_raw(v));
        }
    }
}

#[no_mangle]
pub extern "C" fn lip_value_extract_tag(v: *mut Value) -> c_int {
    if v.is_null() {
        return Tag::None as c_int;
    }
    unsafe { (*v).tag as c_int }
}

#[no_mangle]
pub extern "C" fn lip_value_extract_payload(v: *mut Value) -> i64 {
    if v.is_null() {
        return 0;
    }
    unsafe { (*v).payload as i64 }
}

/// Retain one reference to the heap payload described by tag + payload.
#[no_mangle]
pub extern "C" fn lip_retain_from_struct(tag: c_int, payload: i64) {
    retain_tag_payload(Tag::from_int(tag), payload as u64);
}

/// Release one reference to the heap payload described by tag + payload.
#[no_mangle]
pub extern "C" fn lip_release_from_struct(tag: c_int, payload: i64, owns_payload: c_int) {
    if owns_payload != 0 {
        release_tag_payload(Tag::from_int(tag), payload as u64);
    }
}

/// Check a non-zero integer divisor.
#[no_mangle]
pub extern "C" fn lip_check_zero_int(d: i64) {
    if d == 0 {
        fail("division by zero");
    }
}

/// Report a read of an unassigned variable. Generated code calls this when a
/// local without a global fallback (or a global at top level) is read before
/// assignment.
#[no_mangle]
pub extern "C" fn lip_unset_fail() {
    fail("Undefined variable");
}

// ---- Arithmetic helpers ----

fn numeric(a: &Value, b: &Value) -> Option<(f64, f64)> {
    let av = match a.tag {
        Tag::Int => Some(a.as_i64() as f64),
        Tag::Decimal => Some(a.as_f64()),
        _ => None,
    };
    let bv = match b.tag {
        Tag::Int => Some(b.as_i64() as f64),
        Tag::Decimal => Some(b.as_f64()),
        _ => None,
    };
    av.zip(bv)
}

fn check_not_bool(a: &Value, b: &Value) {
    if a.tag == Tag::Bool || b.tag == Tag::Bool {
        fail("Cannot use booleans in arithmetic");
    }
}

fn both_ints(a: &Value, b: &Value) -> bool {
    a.tag == Tag::Int && b.tag == Tag::Int
}

/// Extract an integer exponent safely.
fn pow_int(base: i64, exp: i64) -> Value {
    if exp < 0 {
        if base == 0 {
            fail("0 cannot be raised to a negative power");
        }
        return Value::decimal((base as f64).powf(exp as f64));
    }
    match base.checked_pow(exp.min(u32::MAX as i64) as u32) {
        Some(v) => Value::int(v),
        None => fail("integer exponentiation overflow"),
    }
}

fn binop(a: &Value, b: &Value, op: &str) -> Value {
    match op {
        "add" => {
            if a.tag == Tag::Bool || b.tag == Tag::Bool {
                if matches!(a.tag, Tag::String | Tag::StaticString)
                    || matches!(b.tag, Tag::String | Tag::StaticString)
                {
                    // fallthrough to type error below
                }
                fail("Cannot use booleans in arithmetic");
            }
            let a_is_str = matches!(a.tag, Tag::String | Tag::StaticString);
            let b_is_str = matches!(b.tag, Tag::String | Tag::StaticString);
            if a_is_str && b_is_str {
                let mut s = unsafe { str_ref(a) }.to_string();
                s.push_str(unsafe { str_ref(b) });
                return alloc_str(s);
            }
            if a.tag == Tag::List && b.tag == Tag::List {
                let mut items = unsafe { list_ref(a) }.clone_refs();
                items.extend(unsafe { list_ref(b) }.iter().map(|x| x.clone_ref()));
                return alloc_list(items);
            }
            if a.tag == Tag::Tuple && b.tag == Tag::Tuple {
                let mut items = unsafe { tuple_ref(a) }.clone_refs();
                items.extend(unsafe { tuple_ref(b) }.iter().map(|x| x.clone_ref()));
                return alloc_tuple(items);
            }
            num_binop(a, b, op, |x, y| x + y)
        }
        "sub" => {
            check_not_bool(a, b);
            num_binop(a, b, op, |x, y| x - y)
        }
        "mul" => {
            check_not_bool(a, b);
            let a_is_str = matches!(a.tag, Tag::String | Tag::StaticString);
            let b_is_str = matches!(b.tag, Tag::String | Tag::StaticString);
            if (a_is_str && b.tag == Tag::Int) || (b_is_str && a.tag == Tag::Int) {
                let (sval, count) = if a_is_str {
                    (a, b.as_i64())
                } else {
                    (b, a.as_i64())
                };
                let text = unsafe { str_ref(sval) };
                if count <= 0 {
                    return alloc_str(String::new());
                }
                let n = count as usize;
                let mut out = String::with_capacity(text.len().saturating_mul(n));
                for _ in 0..n {
                    out.push_str(text);
                }
                return alloc_str(out);
            }
            if (a.tag == Tag::List && b.tag == Tag::Int)
                || (b.tag == Tag::List && a.tag == Tag::Int)
            {
                let (lval, count) = if a.tag == Tag::List {
                    (a, b.as_i64())
                } else {
                    (b, a.as_i64())
                };
                let src = unsafe { list_ref(lval) };
                let mut out = Vec::new();
                for _ in 0..count.max(0) {
                    out.extend(src.iter().map(|x| x.clone_ref()));
                }
                return alloc_list(out);
            }
            if (a.tag == Tag::Tuple && b.tag == Tag::Int)
                || (b.tag == Tag::Tuple && a.tag == Tag::Int)
            {
                let (tval, count) = if a.tag == Tag::Tuple {
                    (a, b.as_i64())
                } else {
                    (b, a.as_i64())
                };
                let src = unsafe { tuple_ref(tval) };
                let mut out = Vec::new();
                for _ in 0..count.max(0) {
                    out.extend(src.iter().map(|x| x.clone_ref()));
                }
                return alloc_tuple(out);
            }
            num_binop(a, b, op, |x, y| x * y)
        }
        "div" => {
            check_not_bool(a, b);
            let (x, y) =
                numeric(a, b).unwrap_or_else(|| fail("Arithmetic requires numeric operands"));
            if y == 0.0 {
                fail("division by zero");
            }
            Value::decimal(x / y)
        }
        "mod" => {
            check_not_bool(a, b);
            if !numeric(a, b).is_some() {
                fail("Arithmetic requires numeric operands");
            }
            if both_ints(a, b) {
                let ai = a.as_i64();
                let bi = b.as_i64();
                if bi == 0 {
                    fail("division by zero");
                }
                let mut r = ai % bi;
                if r != 0 && (ai < 0) != (bi < 0) {
                    r += bi;
                }
                return Value::int(r);
            }
            let x = match a.tag {
                Tag::Int => a.as_i64() as f64,
                _ => a.as_f64(),
            };
            let y = match b.tag {
                Tag::Int => b.as_i64() as f64,
                _ => b.as_f64(),
            };
            if y == 0.0 {
                fail("division by zero");
            }
            Value::decimal(x - (x / y).floor() * y)
        }
        "pow" => {
            check_not_bool(a, b);
            match (a.tag, b.tag) {
                (Tag::Int, Tag::Int) => pow_int(a.as_i64(), b.as_i64()),
                (Tag::Int, Tag::Decimal)
                | (Tag::Decimal, Tag::Int)
                | (Tag::Decimal, Tag::Decimal) => {
                    let x = if a.tag == Tag::Int {
                        a.as_i64() as f64
                    } else {
                        a.as_f64()
                    };
                    let y = if b.tag == Tag::Int {
                        b.as_i64() as f64
                    } else {
                        b.as_f64()
                    };
                    if x == 0.0 && y < 0.0 {
                        fail("0 cannot be raised to a negative power");
                    }
                    Value::decimal(x.powf(y))
                }
                _ => fail("Arithmetic requires numeric operands"),
            }
        }
        _ => fail("Unknown arithmetic operator"),
    }
}

fn num_binop(a: &Value, b: &Value, op: &str, f: impl Fn(f64, f64) -> f64) -> Value {
    if both_ints(a, b) {
        let x = a.as_i64();
        let y = b.as_i64();
        return match op {
            "add" => Value::int(x.wrapping_add(y)),
            "sub" => Value::int(x.wrapping_sub(y)),
            "mul" => Value::int(x.wrapping_mul(y)),
            _ => unreachable!(),
        };
    }
    if let Some((x, y)) = numeric(a, b) {
        return Value::decimal(f(x, y));
    }
    fail("Arithmetic requires numeric operands");
}

trait CloneRefs {
    fn clone_refs(&self) -> Vec<Value>;
}

impl CloneRefs for Vec<Value> {
    fn clone_refs(&self) -> Vec<Value> {
        self.iter().map(|v| v.clone_ref()).collect()
    }
}

fn cmp_operands(a: &Value, b: &Value) -> std::cmp::Ordering {
    if a.tag == Tag::Bool || b.tag == Tag::Bool {
        fail("Cannot compare booleans");
    }
    let a_str = matches!(a.tag, Tag::String | Tag::StaticString);
    let b_str = matches!(b.tag, Tag::String | Tag::StaticString);
    if a_str || b_str {
        if a_str && b_str {
            return unsafe { str_ref(a) }.cmp(unsafe { str_ref(b) });
        }
        fail("Cannot compare values of different types");
    }
    // The reference implementation requires exact type equality for
    // ordering comparisons (int vs decimal is an error).
    if a.tag != b.tag {
        fail("Cannot compare values of different types");
    }
    match a.tag {
        Tag::Int => a.as_i64().cmp(&b.as_i64()),
        Tag::Decimal => a
            .as_f64()
            .partial_cmp(&b.as_f64())
            .unwrap_or(std::cmp::Ordering::Equal),
        _ => fail("Comparison requires numeric or string operands"),
    }
}

fn binop_c(a: *mut Value, b: *mut Value, op: &str) -> *mut Value {
    if a.is_null() || b.is_null() {
        fail("missing operand");
    }
    unsafe { wrap(binop(&*a, &*b, op)) }
}

#[no_mangle]
pub extern "C" fn lip_add(a: *mut Value, b: *mut Value) -> *mut Value {
    binop_c(a, b, "add")
}
#[no_mangle]
pub extern "C" fn lip_sub(a: *mut Value, b: *mut Value) -> *mut Value {
    binop_c(a, b, "sub")
}
#[no_mangle]
pub extern "C" fn lip_mul(a: *mut Value, b: *mut Value) -> *mut Value {
    binop_c(a, b, "mul")
}
#[no_mangle]
pub extern "C" fn lip_div(a: *mut Value, b: *mut Value) -> *mut Value {
    binop_c(a, b, "div")
}
#[no_mangle]
pub extern "C" fn lip_mod(a: *mut Value, b: *mut Value) -> *mut Value {
    binop_c(a, b, "mod")
}
#[no_mangle]
pub extern "C" fn lip_pow(a: *mut Value, b: *mut Value) -> *mut Value {
    binop_c(a, b, "pow")
}

#[no_mangle]
pub extern "C" fn lip_neg(v: *mut Value) -> *mut Value {
    if v.is_null() {
        return wrap(Value::none());
    }
    let val = unsafe { &*v };
    if val.tag == Tag::Bool {
        fail("Cannot negate a boolean");
    }
    match val.tag {
        Tag::Int => wrap(Value::int(val.as_i64().wrapping_neg())),
        Tag::Decimal => wrap(Value::decimal(-val.as_f64())),
        _ => fail("Unary minus requires a numeric operand"),
    }
}

// ---- Comparisons / logic ----

#[no_mangle]
pub extern "C" fn lip_eq(a: *mut Value, b: *mut Value) -> *mut Value {
    if a.is_null() || b.is_null() {
        fail("missing operand");
    }
    let (a, b) = unsafe { (&*a, &*b) };
    wrap(Value::boolean(deep_eq(a, b, 0)))
}

#[no_mangle]
pub extern "C" fn lip_ne(a: *mut Value, b: *mut Value) -> *mut Value {
    if a.is_null() || b.is_null() {
        fail("missing operand");
    }
    let (a, b) = unsafe { (&*a, &*b) };
    wrap(Value::boolean(!deep_eq(a, b, 0)))
}

fn cmp_result(
    a: *mut Value,
    b: *mut Value,
    pred: impl Fn(std::cmp::Ordering) -> bool,
) -> *mut Value {
    if a.is_null() || b.is_null() {
        fail("missing operand");
    }
    let (a, b) = unsafe { (&*a, &*b) };
    wrap(Value::boolean(pred(cmp_operands(a, b))))
}

#[no_mangle]
pub extern "C" fn lip_lt(a: *mut Value, b: *mut Value) -> *mut Value {
    cmp_result(a, b, |o| o == std::cmp::Ordering::Less)
}
#[no_mangle]
pub extern "C" fn lip_le(a: *mut Value, b: *mut Value) -> *mut Value {
    cmp_result(a, b, |o| o != std::cmp::Ordering::Greater)
}
#[no_mangle]
pub extern "C" fn lip_gt(a: *mut Value, b: *mut Value) -> *mut Value {
    cmp_result(a, b, |o| o == std::cmp::Ordering::Greater)
}
#[no_mangle]
pub extern "C" fn lip_ge(a: *mut Value, b: *mut Value) -> *mut Value {
    cmp_result(a, b, |o| o != std::cmp::Ordering::Less)
}

#[no_mangle]
pub extern "C" fn lip_and(a: *mut Value, b: *mut Value) -> *mut Value {
    if a.is_null() || b.is_null() {
        return wrap(Value::boolean(false));
    }
    let (a, b) = unsafe { (&*a, &*b) };
    wrap(Value::boolean(is_truthy(a) && is_truthy(b)))
}

#[no_mangle]
pub extern "C" fn lip_or(a: *mut Value, b: *mut Value) -> *mut Value {
    if a.is_null() || b.is_null() {
        return wrap(Value::boolean(false));
    }
    let (a, b) = unsafe { (&*a, &*b) };
    wrap(Value::boolean(is_truthy(a) || is_truthy(b)))
}

#[no_mangle]
pub extern "C" fn lip_not(v: *mut Value) -> *mut Value {
    if v.is_null() {
        return wrap(Value::boolean(true));
    }
    let val = unsafe { &*v };
    wrap(Value::boolean(!is_truthy(val)))
}

#[no_mangle]
pub extern "C" fn lip_is_truthy(v: *mut Value) -> c_int {
    if v.is_null() {
        return 0;
    }
    c_int::from(is_truthy(unsafe { &*v }))
}

#[no_mangle]
pub extern "C" fn lip_is(a: *mut Value, b: *mut Value) -> *mut Value {
    if a.is_null() || b.is_null() {
        fail("missing operand");
    }
    let (a, b) = unsafe { (&*a, &*b) };
    let same = match (a.tag, b.tag) {
        (Tag::None, Tag::None) => true,
        (Tag::Bool, Tag::Bool) | (Tag::Int, Tag::Int) | (Tag::Decimal, Tag::Decimal) => {
            a.payload == b.payload
        }
        (Tag::String, Tag::String)
        | (Tag::StaticString, Tag::StaticString)
        | (Tag::List, Tag::List)
        | (Tag::Dict, Tag::Dict)
        | (Tag::Set, Tag::Set)
        | (Tag::Tuple, Tag::Tuple)
        | (Tag::File, Tag::File) => a.payload == b.payload,
        _ => false,
    };
    wrap(Value::boolean(same))
}

#[no_mangle]
pub extern "C" fn lip_is_not(a: *mut Value, b: *mut Value) -> *mut Value {
    let r = lip_is(a, b);
    unsafe {
        (*r).payload = u64::from((*r).payload == 0);
    }
    r
}

fn contains_value(haystack: &Value, needle: &Value) -> bool {
    match haystack.tag {
        Tag::List => unsafe { list_ref(haystack) }
            .iter()
            .any(|x| deep_eq(x, needle, 0)),
        Tag::Tuple => unsafe { tuple_ref(haystack) }
            .iter()
            .any(|x| deep_eq(x, needle, 0)),
        Tag::Set => unsafe { set_ref(haystack) }
            .iter()
            .any(|x| deep_eq(x, needle, 0)),
        Tag::Dict => unsafe { dict_ref(haystack) }
            .iter()
            .any(|(k, _)| deep_eq(k, needle, 0)),
        Tag::String | Tag::StaticString => {
            if matches!(needle.tag, Tag::String | Tag::StaticString) {
                unsafe { str_ref(haystack).contains(str_ref(needle)) }
            } else {
                fail("'in <string>' requires string as left operand")
            }
        }
        _ => fail(&format!(
            "Object of type {} is not iterable",
            haystack.tag.type_name()
        )),
    }
}

#[no_mangle]
pub extern "C" fn lip_in(a: *mut Value, b: *mut Value) -> *mut Value {
    if a.is_null() || b.is_null() {
        fail("missing operand");
    }
    let (a, b) = unsafe { (&*a, &*b) };
    wrap(Value::boolean(contains_value(b, a)))
}

#[no_mangle]
pub extern "C" fn lip_not_in(a: *mut Value, b: *mut Value) -> *mut Value {
    if a.is_null() || b.is_null() {
        fail("missing operand");
    }
    let (a, b) = unsafe { (&*a, &*b) };
    wrap(Value::boolean(!contains_value(b, a)))
}

// ---- Printing ----

#[no_mangle]
pub extern "C" fn lip_print(v: *mut Value) {
    if v.is_null() {
        return;
    }
    let value = unsafe { &*v };
    print!("{}", fmt_value(value, false));
}

#[no_mangle]
pub extern "C" fn lip_println() {
    println!();
    let _ = std::io::stdout().flush();
}

#[no_mangle]
pub extern "C" fn lip_print_space() {
    print!(" ");
}

// ---- Conversions and len ----

fn convert_to_string(v: &Value) -> Value {
    alloc_str(fmt_value(v, false))
}

#[no_mangle]
pub extern "C" fn lip_string(v: *mut Value) -> *mut Value {
    if v.is_null() {
        return wrap(alloc_str("none".to_string()));
    }
    wrap(convert_to_string(unsafe { &*v }))
}

fn parse_int_str(s: &str) -> i64 {
    let t = s.trim();
    if let Ok(v) = t.parse::<i64>() {
        return v;
    }
    fail(&format!("invalid literal for integer(): '{s}'"));
}

fn parse_float_str(s: &str) -> f64 {
    let t = s.trim();
    if let Ok(v) = t.parse::<f64>() {
        return v;
    }
    fail(&format!("could not convert string to decimal: '{s}'"));
}

#[no_mangle]
pub extern "C" fn lip_integer(v: *mut Value) -> *mut Value {
    if v.is_null() {
        fail("Cannot convert none to integer");
    }
    let val = unsafe { &*v };
    let out = match val.tag {
        Tag::Bool => Value::int(i64::from(val.as_bool())),
        Tag::Int => Value::int(val.as_i64()),
        Tag::Decimal => {
            let d = val.as_f64();
            if !d.is_finite() {
                fail("Cannot convert non-finite float to integer");
            }
            Value::int(d.trunc() as i64)
        }
        Tag::String | Tag::StaticString => Value::int(parse_int_str(unsafe { str_ref(val) })),
        _ => fail(&format!(
            "Cannot convert {} to integer",
            val.tag.type_name()
        )),
    };
    wrap(out)
}

#[no_mangle]
pub extern "C" fn lip_decimal(v: *mut Value) -> *mut Value {
    if v.is_null() {
        fail("Cannot convert none to decimal");
    }
    let val = unsafe { &*v };
    let out = match val.tag {
        Tag::Bool => Value::decimal(if val.as_bool() { 1.0 } else { 0.0 }),
        Tag::Int => Value::decimal(val.as_i64() as f64),
        Tag::Decimal => Value::decimal(val.as_f64()),
        Tag::String | Tag::StaticString => Value::decimal(parse_float_str(unsafe { str_ref(val) })),
        _ => fail(&format!(
            "Cannot convert {} to decimal",
            val.tag.type_name()
        )),
    };
    wrap(out)
}

#[no_mangle]
pub extern "C" fn lip_bool(v: *mut Value) -> *mut Value {
    if v.is_null() {
        return wrap(Value::boolean(false));
    }
    wrap(Value::boolean(is_truthy(unsafe { &*v })))
}

#[no_mangle]
pub extern "C" fn lip_len(v: *mut Value) -> *mut Value {
    if v.is_null() {
        fail("object of type NoneType has no len()");
    }
    let val = unsafe { &*v };
    let n = match val.tag {
        Tag::String | Tag::StaticString => unsafe { str_ref(val) }.chars().count() as i64,
        Tag::List => unsafe { list_ref(val) }.len() as i64,
        Tag::Tuple => unsafe { tuple_ref(val) }.len() as i64,
        Tag::Set => unsafe { set_ref(val) }.len() as i64,
        Tag::Dict => unsafe { dict_ref(val) }.len() as i64,
        other => fail(&format!(
            "object of type {} has no len()",
            other.type_name()
        )),
    };
    wrap(Value::int(n))
}

// ---- Collections construction ----

unsafe fn args_slice<'a>(n: c_int, args: *const *mut Value) -> Vec<&'a Value> {
    if n <= 0 || args.is_null() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n as usize {
        let p = *args.add(i);
        if p.is_null() {
            fail("internal error: null argument");
        }
        out.push(&*p);
    }
    out
}

#[no_mangle]
pub extern "C" fn lip_list_create(n: c_int, args: *const *mut Value) -> *mut Value {
    let items = unsafe { args_slice(n, args) }
        .into_iter()
        .map(|v| v.clone_ref())
        .collect();
    wrap(alloc_list(items))
}

#[no_mangle]
pub extern "C" fn lip_tuple_create(n: c_int, args: *const *mut Value) -> *mut Value {
    let items = unsafe { args_slice(n, args) }
        .into_iter()
        .map(|v| v.clone_ref())
        .collect();
    wrap(alloc_tuple(items))
}

fn is_hashable(v: &Value) -> bool {
    match v.tag {
        Tag::Tuple => unsafe { tuple_ref(v) }.iter().all(is_hashable),
        Tag::List | Tag::Dict | Tag::Set => false,
        _ => true,
    }
}

fn require_hashable(v: &Value) {
    if !is_hashable(v) {
        fail(&format!("unhashable type: '{}'", v.tag.type_name()));
    }
}

#[no_mangle]
pub extern "C" fn lip_set_create(n: c_int, args: *const *mut Value) -> *mut Value {
    let mut items: Vec<Value> = Vec::new();
    for v in unsafe { args_slice(n, args) } {
        require_hashable(v);
        if !items.iter().any(|x| deep_eq(x, v, 0)) {
            items.push(v.clone_ref());
        }
    }
    wrap(alloc_set(items))
}

#[no_mangle]
pub extern "C" fn lip_dict_create(n: c_int, args: *const *mut Value) -> *mut Value {
    let vals = unsafe { args_slice(n, args) };
    let mut pairs: Vec<(Value, Value)> = Vec::new();
    let mut i = 0;
    while i + 1 < vals.len() {
        let k = vals[i];
        let v = vals[i + 1];
        require_hashable(k);
        if let Some(existing) = pairs.iter_mut().find(|(ek, _)| deep_eq(ek, k, 0)) {
            release_tag_payload(existing.1.tag, existing.1.payload);
            existing.1 = v.clone_ref();
        } else {
            pairs.push((k.clone_ref(), v.clone_ref()));
        }
        i += 2;
    }
    wrap(alloc_dict(pairs))
}

fn index_to_i64(idx: &Value, what: &str) -> i64 {
    match idx.tag {
        Tag::Int => idx.as_i64(),
        _ => fail(&format!(
            "{what} indices must be integers, not {}",
            idx.tag.type_name()
        )),
    }
}

fn normalize_index(index: i64, len: i64) -> Option<usize> {
    let i = if index < 0 { len + index } else { index };
    if i < 0 || i >= len {
        None
    } else {
        Some(i as usize)
    }
}

#[no_mangle]
pub extern "C" fn lip_index(obj: *mut Value, idx: *mut Value) -> *mut Value {
    if obj.is_null() || idx.is_null() {
        fail("missing operand for indexing");
    }
    let (obj, idx) = unsafe { (&*obj, &*idx) };
    match obj.tag {
        Tag::List => {
            let items = unsafe { list_ref(obj) };
            let i = index_to_i64(idx, "list");
            match normalize_index(i, items.len() as i64) {
                Some(pos) => wrap(items[pos].clone_ref()),
                None => fail("list index out of range"),
            }
        }
        Tag::Tuple => {
            let items = unsafe { tuple_ref(obj) };
            let i = index_to_i64(idx, "tuple");
            match normalize_index(i, items.len() as i64) {
                Some(pos) => wrap(items[pos].clone_ref()),
                None => fail("tuple index out of range"),
            }
        }
        Tag::String | Tag::StaticString => {
            let s = unsafe { str_ref(obj) };
            let chars: Vec<char> = s.chars().collect();
            let i = index_to_i64(idx, "string");
            match normalize_index(i, chars.len() as i64) {
                Some(pos) => wrap(alloc_str(chars[pos].to_string())),
                None => fail("string index out of range"),
            }
        }
        Tag::Dict => {
            let pairs = unsafe { dict_ref(obj) };
            match pairs.iter().find(|(k, _)| deep_eq(k, idx, 0)) {
                Some((_, v)) => wrap(v.clone_ref()),
                None => fail(&format!("Key not found: {}", fmt_value(idx, true))),
            }
        }
        other => fail(&format!(
            "Object of type {} is not indexable",
            other.type_name()
        )),
    }
}

fn opt_index(v: *const Value, what: &str) -> Option<i64> {
    if v.is_null() {
        return None;
    }
    let v = unsafe { &*v };
    if v.tag == Tag::None {
        return None;
    }
    match v.tag {
        Tag::Int => Some(v.as_i64()),
        _ => fail(&format!(
            "{what} indices must be integers, not {}",
            v.tag.type_name()
        )),
    }
}

fn slice_indices(len: i64, start: Option<i64>, stop: Option<i64>, step: i64) -> Vec<usize> {
    if step == 0 {
        fail("slice step cannot be zero");
    }
    let mut out = Vec::new();
    if step > 0 {
        let mut s = match start {
            Some(v) => v,
            None => 0,
        };
        if s < 0 {
            s += len;
        }
        s = s.clamp(0, len);
        let mut e = match stop {
            Some(v) => v,
            None => len,
        };
        if e < 0 {
            e += len;
        }
        e = e.clamp(0, len);
        let mut i = s;
        while i < e {
            out.push(i as usize);
            i += step;
        }
    } else {
        let mut s = match start {
            Some(v) => {
                let mut x = v;
                if x < 0 {
                    x += len;
                }
                x.clamp(-1, len - 1)
            }
            None => len - 1,
        };
        if len == 0 {
            s = -1;
        }
        let e = match stop {
            Some(v) => {
                let mut x = v;
                if x < 0 {
                    x += len;
                }
                x.clamp(-1, len - 1)
            }
            None => -1,
        };
        let mut i = s;
        while i > e {
            out.push(i as usize);
            i += step;
        }
    }
    out
}

#[no_mangle]
pub extern "C" fn lip_slice(
    obj: *mut Value,
    start: *mut Value,
    stop: *mut Value,
    step: *mut Value,
) -> *mut Value {
    if obj.is_null() {
        fail("missing operand for slicing");
    }
    let obj = unsafe { &*obj };
    let st = opt_index(start, "slice");
    let sp = opt_index(stop, "slice");
    let step_v = opt_index(step, "slice").unwrap_or(1);
    match obj.tag {
        Tag::List => {
            let items = unsafe { list_ref(obj) };
            let idxs = slice_indices(items.len() as i64, st, sp, step_v);
            let out = idxs.into_iter().map(|i| items[i].clone_ref()).collect();
            wrap(alloc_list(out))
        }
        Tag::Tuple => {
            let items = unsafe { tuple_ref(obj) };
            let idxs = slice_indices(items.len() as i64, st, sp, step_v);
            let out = idxs.into_iter().map(|i| items[i].clone_ref()).collect();
            wrap(alloc_tuple(out))
        }
        Tag::String | Tag::StaticString => {
            let s = unsafe { str_ref(obj) };
            let chars: Vec<char> = s.chars().collect();
            let idxs = slice_indices(chars.len() as i64, st, sp, step_v);
            let out: String = idxs.into_iter().map(|i| chars[i]).collect();
            wrap(alloc_str(out))
        }
        other => fail(&format!(
            "Object of type {} is not sliceable",
            other.type_name()
        )),
    }
}

#[no_mangle]
pub extern "C" fn lip_set_index(obj: *mut Value, idx: *mut Value, val: *mut Value) -> *mut Value {
    if obj.is_null() || idx.is_null() || val.is_null() {
        fail("missing operand for item assignment");
    }
    let (obj, idx, val) = unsafe { (&*obj, &*idx, &*val) };
    match obj.tag {
        Tag::List => {
            let items = unsafe { list_mut(obj) };
            let i = index_to_i64(idx, "list");
            match normalize_index(i, items.len() as i64) {
                Some(pos) => {
                    release_tag_payload(items[pos].tag, items[pos].payload);
                    items[pos] = val.clone_ref();
                }
                None => fail("list assignment index out of range"),
            }
        }
        Tag::Dict => {
            require_hashable(idx);
            let pairs = unsafe { dict_mut(obj) };
            if let Some(existing) = pairs.iter_mut().find(|(k, _)| deep_eq(k, idx, 0)) {
                release_tag_payload(existing.1.tag, existing.1.payload);
                existing.1 = val.clone_ref();
            } else {
                pairs.push((idx.clone_ref(), val.clone_ref()));
            }
        }
        other => fail(&format!(
            "Object of type {} does not support item assignment",
            other.type_name()
        )),
    }
    wrap(Value::none())
}

#[no_mangle]
pub extern "C" fn lip_set_slice(
    obj: *mut Value,
    start: *mut Value,
    stop: *mut Value,
    step: *mut Value,
    val: *mut Value,
) -> *mut Value {
    if obj.is_null() || val.is_null() {
        fail("missing operand for slice assignment");
    }
    let (obj, val) = unsafe { (&*obj, &*val) };
    if obj.tag != Tag::List {
        fail(&format!(
            "Object of type {} does not support slice assignment",
            obj.tag.type_name()
        ));
    }
    let st = opt_index(start, "slice");
    let sp = opt_index(stop, "slice");
    let step_v = opt_index(step, "slice");
    let replacement: Vec<Value> = match val.tag {
        Tag::List => unsafe { list_ref(val) }.clone_refs(),
        Tag::Tuple => unsafe { tuple_ref(val) }.clone_refs(),
        Tag::String | Tag::StaticString => unsafe { str_ref(val) }
            .chars()
            .map(|c| alloc_str(c.to_string()))
            .collect(),
        other => fail(&format!(
            "can only assign an iterable, not {}",
            other.type_name()
        )),
    };

    let items = unsafe { list_mut(obj) };
    let len = items.len() as i64;
    let step_norm = step_v.unwrap_or(1);
    if step_norm == 0 {
        fail("slice step cannot be zero");
    }
    if step_v.is_some() && step_norm != 1 {
        let idxs = slice_indices(len, st, sp, step_norm);
        if idxs.len() != replacement.len() {
            fail("attempt to assign sequence of wrong size to extended slice");
        }
        for (pos, val) in idxs.into_iter().zip(replacement.into_iter()) {
            release_tag_payload(items[pos].tag, items[pos].payload);
            items[pos] = val;
        }
        return wrap(Value::none());
    }
    // Contiguous slice assignment.
    let mut s = st.unwrap_or(0);
    if s < 0 {
        s += len;
    }
    s = s.clamp(0, len);
    let mut e = sp.unwrap_or(len);
    if e < 0 {
        e += len;
    }
    e = e.clamp(0, len);
    if e < s {
        e = s;
    }
    let s = s as usize;
    let e = e as usize;
    let removed: Vec<Value> = items.splice(s..e, replacement).collect();
    for v in removed {
        release_tag_payload(v.tag, v.payload);
    }
    wrap(Value::none())
}

// ---- Range ----

fn make_range(start: i64, stop: i64, step: i64) -> Value {
    if step == 0 {
        fail("range() step must not be zero");
    }
    let mut items = Vec::new();
    if step > 0 {
        let mut cur = start;
        while cur < stop {
            items.push(Value::int(cur));
            match cur.checked_add(step) {
                Some(next) => cur = next,
                None => break,
            }
        }
    } else {
        let mut cur = start;
        while cur > stop {
            items.push(Value::int(cur));
            match cur.checked_add(step) {
                Some(next) => cur = next,
                None => break,
            }
        }
    }
    alloc_list(items)
}

fn make_range_decimal(start: f64, stop: f64, step: f64) -> Value {
    if step == 0.0 {
        fail("range() step must not be zero");
    }
    let mut items = Vec::new();
    if step > 0.0 {
        let mut cur = start;
        while cur < stop {
            items.push(Value::decimal(cur));
            let next = cur + step;
            if !next.is_finite() || (step > 0.0 && next < cur) {
                break;
            }
            cur = next;
        }
    } else {
        let mut cur = start;
        while cur > stop {
            items.push(Value::decimal(cur));
            let next = cur + step;
            if !next.is_finite() || (step < 0.0 && next > cur) {
                break;
            }
            cur = next;
        }
    }
    alloc_list(items)
}

#[no_mangle]
pub extern "C" fn lip_range_create(n: c_int, args: *const *mut Value) -> *mut Value {
    let vals = unsafe { args_slice(n, args) };
    if vals.is_empty() || vals.len() > 3 {
        fail("range() takes 1 to 3 arguments");
    }
    // Check argument types. If exactly one argument and it's a decimal,
    // truncate to int (matching Python reference behaviour where range(2.0)
    // is treated as range(2)). Otherwise, if any argument is decimal, use
    // decimal range.
    let dec_count = vals.iter().filter(|v| v.tag == Tag::Decimal).count();
    if dec_count > 0 {
        if dec_count == 1 && vals.len() == 1 {
            // Single decimal argument: truncate to int, use integer range.
            let v = &vals[0];
            let stop = match v.tag {
                Tag::Decimal => v.as_f64().trunc() as i64,
                _ => unreachable!(),
            };
            wrap(make_range(0, stop, 1))
        } else {
            let mut decs: Vec<f64> = Vec::new();
            for v in vals {
                match v.tag {
                    Tag::Int => decs.push(v.as_i64() as f64),
                    Tag::Decimal => decs.push(v.as_f64()),
                    _ => fail("range() arguments must be numeric"),
                }
            }
            let (start, stop, step) = match decs.len() {
                1 => (0.0, decs[0], 1.0),
                2 => (decs[0], decs[1], 1.0),
                _ => (decs[0], decs[1], decs[2]),
            };
            wrap(make_range_decimal(start, stop, step))
        }
    } else {
        let mut ints: Vec<i64> = Vec::new();
        for v in vals {
            match v.tag {
                Tag::Int => ints.push(v.as_i64()),
                _ => fail("range() arguments must be integers"),
            }
        }
        let (start, stop, step) = match ints.len() {
            1 => (0, ints[0], 1),
            2 => (ints[0], ints[1], 1),
            _ => (ints[0], ints[1], ints[2]),
        };
        wrap(make_range(start, stop, step))
    }
}

// ---- Methods ----

fn arg_at<'a>(args: &'a [&'a Value], i: usize, method: &str) -> &'a Value {
    args.get(i)
        .copied()
        .unwrap_or_else(|| fail(&format!("{method}() missing required argument")))
}

fn need_str<'a>(v: &'a Value, what: &str) -> &'a str {
    match v.tag {
        Tag::String | Tag::StaticString => unsafe { str_ref(v) },
        other => fail(&format!(
            "{what} must be a string, not {}",
            other.type_name()
        )),
    }
}

fn collection_to_vec(v: &Value) -> Vec<Value> {
    match v.tag {
        Tag::List => unsafe { list_ref(v) }.clone_refs(),
        Tag::Tuple => unsafe { tuple_ref(v) }.clone_refs(),
        Tag::String | Tag::StaticString => unsafe { str_ref(v) }
            .chars()
            .map(|c| alloc_str(c.to_string()))
            .collect(),
        Tag::Set => unsafe { set_ref(v) }.clone_refs(),
        Tag::Dict => unsafe { dict_ref(v) }
            .iter()
            .map(|(k, _)| k.clone_ref())
            .collect(),
        other => fail(&format!(
            "Object of type {} is not iterable",
            other.type_name()
        )),
    }
}

fn opt_int_arg(args: &[&Value], i: usize, method: &str) -> Option<i64> {
    match args.get(i) {
        None => None,
        Some(v) if v.tag == Tag::None => None,
        Some(v) => Some(index_to_i64(v, method)),
    }
}

fn opt_str_arg<'a>(args: &'a [&'a Value], i: usize, what: &str) -> Option<&'a str> {
    match args.get(i) {
        None => None,
        Some(v) if v.tag == Tag::None => None,
        Some(v) => Some(need_str(v, what)),
    }
}

fn string_bounds(s: &str, start: Option<i64>, end: Option<i64>) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len() as i64;
    let mut a = start.unwrap_or(0);
    if a < 0 {
        a += len;
    }
    a = a.clamp(0, len);
    let mut b = end.unwrap_or(len);
    if b < 0 {
        b += len;
    }
    b = b.clamp(0, len);
    if b < a {
        b = a;
    }
    chars[a as usize..b as usize].iter().collect()
}

fn title_case(s: &str) -> String {
    let mut out = String::new();
    let mut new_word = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            if new_word {
                for u in c.to_uppercase() {
                    out.push(u);
                }
            } else {
                for l in c.to_lowercase() {
                    out.push(l);
                }
            }
            new_word = false;
        } else {
            out.push(c);
            new_word = true;
        }
    }
    out
}

fn swap_case(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_uppercase() {
            for l in c.to_lowercase() {
                out.push(l);
            }
        } else if c.is_lowercase() {
            for u in c.to_uppercase() {
                out.push(u);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn pad_string(s: &str, width: i64, fillchar: Option<&str>, mode: &str) -> Value {
    let fill = fillchar.unwrap_or(" ");
    let mut fill_chars = fill.chars();
    let ch = fill_chars.next().unwrap_or(' ');
    if fill_chars.next().is_some() {
        fail("The fill character must be exactly one character long");
    }
    let len = s.chars().count() as i64;
    let pad = (width - len).max(0) as usize;
    let out = match mode {
        "center" => {
            let left = pad / 2;
            let right = pad - left;
            format!(
                "{}{}{}",
                std::iter::repeat(ch).take(left).collect::<String>(),
                s,
                std::iter::repeat(ch).take(right).collect::<String>()
            )
        }
        "left" => format!(
            "{}{}",
            s,
            std::iter::repeat(ch).take(pad).collect::<String>()
        ),
        _ => format!(
            "{}{}",
            std::iter::repeat(ch).take(pad).collect::<String>(),
            s
        ),
    };
    alloc_str(out)
}

fn list_like_count(items: &[Value], v: &Value) -> i64 {
    items.iter().filter(|x| deep_eq(x, v, 0)).count() as i64
}

fn method_call(obj: &Value, method: &str, args: &[&Value]) -> Value {
    match obj.tag {
        Tag::String | Tag::StaticString => {
            let s = unsafe { str_ref(obj) };
            match method {
                "upper" => alloc_str(s.to_uppercase()),
                "lower" => alloc_str(s.to_lowercase()),
                "capitalize" => {
                    let mut chars = s.chars();
                    let mut out = String::new();
                    if let Some(c) = chars.next() {
                        for u in c.to_uppercase() {
                            out.push(u);
                        }
                        for rest in chars {
                            for l in rest.to_lowercase() {
                                out.push(l);
                            }
                        }
                    }
                    alloc_str(out)
                }
                "title" => alloc_str(title_case(s)),
                "swapcase" => alloc_str(swap_case(s)),
                "strip" | "lstrip" | "rstrip" => {
                    let chars = opt_str_arg(args, 0, "strip() argument");
                    let res = match (method, chars) {
                        ("strip", Some(cs)) => s.trim_matches(|c| cs.contains(c)),
                        ("strip", None) => s.trim(),
                        ("lstrip", Some(cs)) => s.trim_start_matches(|c| cs.contains(c)),
                        ("lstrip", None) => s.trim_start(),
                        ("rstrip", Some(cs)) => s.trim_end_matches(|c| cs.contains(c)),
                        _ => s.trim_end(),
                    };
                    alloc_str(res.to_string())
                }
                "replace" => {
                    let old = need_str(arg_at(args, 0, method), "replace() argument");
                    let new = need_str(arg_at(args, 1, method), "replace() argument");
                    let count = opt_int_arg(args, 2, method);
                    let out = match count {
                        Some(n) if n >= 0 => s.replacen(old, new, n as usize),
                        _ => s.replace(old, new),
                    };
                    alloc_str(out)
                }
                "split" | "rsplit" => {
                    let sep = opt_str_arg(args, 0, "split() separator");
                    let maxsplit = opt_int_arg(args, 1, method).unwrap_or(-1);
                    let mut parts: Vec<String> = if let Some(sep) = sep {
                        if sep.is_empty() {
                            fail("empty separator");
                        }
                        if maxsplit < 0 {
                            s.split(sep).map(|x| x.to_string()).collect()
                        } else if method == "split" {
                            s.splitn((maxsplit + 1) as usize, sep)
                                .map(|x| x.to_string())
                                .collect()
                        } else {
                            // rsplit: split from the right, at most maxsplit times.
                            // Join all but the last `keep` parts with sep as the head,
                            // then append the last `keep` parts individually.
                            let all: Vec<&str> = s.split(sep).collect();
                            let keep = maxsplit as usize;
                            if all.len() <= keep + 1 {
                                all.into_iter().map(|x| x.to_string()).collect()
                            } else {
                                let head = all[..all.len() - keep].join(sep);
                                let mut out: Vec<String> = vec![head];
                                out.extend(all[all.len() - keep..].iter().map(|x| x.to_string()));
                                out
                            }
                        }
                    } else if maxsplit == 0 {
                        vec![s.trim_start().to_string()]
                    } else {
                        let all: Vec<&str> = s.split_whitespace().collect();
                        if maxsplit < 0 || all.len() <= maxsplit as usize + 1 {
                            all.into_iter().map(|x| x.to_string()).collect()
                        } else {
                            // Preserve the original remainder (including its
                            // trailing whitespace) after the maxsplit-th split.
                            let mut out: Vec<String> = Vec::new();
                            let mut rest = s.trim_start();
                            let mut remaining = maxsplit;
                            while remaining > 0 && !rest.is_empty() {
                                match rest.find(char::is_whitespace) {
                                    Some(idx) => {
                                        out.push(rest[..idx].to_string());
                                        rest = rest[idx..].trim_start();
                                        remaining -= 1;
                                    }
                                    None => break,
                                }
                            }
                            if !rest.is_empty() {
                                out.push(rest.to_string());
                            }
                            out
                        }
                    };
                    parts.shrink_to_fit();
                    let items = parts.drain(..).map(alloc_str).collect();
                    alloc_list(items)
                }
                "join" => {
                    let sep = s;
                    let list = arg_at(args, 0, method);
                    let vals = collection_to_vec(list);
                    let mut parts = Vec::new();
                    for v in &vals {
                        parts.push(need_str(v, "join() item").to_string());
                        release_tag_payload(v.tag, v.payload);
                    }
                    alloc_str(parts.join(sep))
                }
                "startswith" | "endswith" => {
                    let affix = need_str(arg_at(args, 0, method), "startswith() argument");
                    let start = opt_int_arg(args, 1, method);
                    let end = opt_int_arg(args, 2, method);
                    let sub = if start.is_some() || end.is_some() {
                        string_bounds(s, start, end)
                    } else {
                        s.to_string()
                    };
                    Value::boolean(if method == "startswith" {
                        sub.starts_with(affix)
                    } else {
                        sub.ends_with(affix)
                    })
                }
                "find" | "rfind" | "index" | "rindex" => {
                    let needle = need_str(arg_at(args, 0, method), "find() argument");
                    let start = opt_int_arg(args, 1, method);
                    let end = opt_int_arg(args, 2, method);
                    let sub = if start.is_some() || end.is_some() {
                        string_bounds(s, start, end)
                    } else {
                        s.to_string()
                    };
                    let pos = if method.starts_with('r') {
                        sub.rfind(needle)
                    } else {
                        sub.find(needle)
                    };
                    match pos {
                        Some(byte_idx) => Value::int(sub[..byte_idx].chars().count() as i64),
                        None if method == "index" || method == "rindex" => {
                            fail("substring not found")
                        }
                        None => Value::int(-1),
                    }
                }
                "count" => {
                    let needle = need_str(arg_at(args, 0, method), "count() argument");
                    let start = opt_int_arg(args, 1, method);
                    let end = opt_int_arg(args, 2, method);
                    let sub = if start.is_some() || end.is_some() {
                        string_bounds(s, start, end)
                    } else {
                        s.to_string()
                    };
                    Value::int(sub.matches(needle).count() as i64)
                }
                "center" | "ljust" | "rjust" => {
                    let width = index_to_i64(arg_at(args, 0, method), method);
                    let fill = opt_str_arg(args, 1, "fill character");
                    let mode = match method {
                        "center" => "center",
                        "ljust" => "left",
                        _ => "right",
                    };
                    pad_string(s, width, fill, mode)
                }
                "zfill" => {
                    let width = index_to_i64(arg_at(args, 0, method), method);
                    let len = s.chars().count() as i64;
                    if width <= len {
                        alloc_str(s.to_string())
                    } else {
                        let pad = (width - len) as usize;
                        let zeros: String = std::iter::repeat('0').take(pad).collect();
                        if let Some(rest) = s.strip_prefix('-') {
                            alloc_str(format!("-{zeros}{rest}"))
                        } else if let Some(rest) = s.strip_prefix('+') {
                            alloc_str(format!("+{zeros}{rest}"))
                        } else {
                            alloc_str(format!("{zeros}{s}"))
                        }
                    }
                }
                "isdigit" => Value::boolean(!s.is_empty() && s.chars().all(|c| c.is_numeric())),
                "isalpha" => Value::boolean(!s.is_empty() && s.chars().all(|c| c.is_alphabetic())),
                "isalnum" => {
                    Value::boolean(!s.is_empty() && s.chars().all(|c| c.is_alphanumeric()))
                }
                "isspace" => Value::boolean(!s.is_empty() && s.chars().all(char::is_whitespace)),
                "islower" => Value::boolean(
                    s.chars().any(char::is_lowercase) && !s.chars().any(char::is_uppercase),
                ),
                "isupper" => Value::boolean(
                    s.chars().any(char::is_uppercase) && !s.chars().any(char::is_lowercase),
                ),
                _ => fail(&format!("Object has no method '{method}'")),
            }
        }
        Tag::List => match method {
            "append" => {
                // Clone the argument before taking a mutable borrow of the
                // receiver; arguments may alias the receiver (`x.append(x)`).
                let v = arg_at(args, 0, method).clone_ref();
                unsafe { list_mut(obj) }.push(v);
                Value::none()
            }
            "extend" => {
                // Snapshot the iterable before mutating the receiver so
                // `x.extend(x)` is well-defined and does not alias a live
                // mutable borrow.
                let mut add = collection_to_vec(arg_at(args, 0, method));
                unsafe { list_mut(obj) }.append(&mut add);
                Value::none()
            }
            "insert" => {
                let idx = index_to_i64(arg_at(args, 0, method), "list");
                let val = arg_at(args, 1, method).clone_ref();
                let items = unsafe { list_mut(obj) };
                let len = items.len() as i64;
                let pos = if idx < 0 {
                    (len + idx).clamp(0, len)
                } else {
                    idx.clamp(0, len)
                } as usize;
                items.insert(pos, val);
                Value::none()
            }
            "pop" => {
                let items = unsafe { list_mut(obj) };
                if items.is_empty() {
                    fail("pop from empty list");
                }
                let idx = if let Some(v) = args.first() {
                    index_to_i64(v, "list")
                } else {
                    -1
                };
                let len = items.len() as i64;
                match normalize_index(idx, len) {
                    Some(pos) => items.remove(pos),
                    None => fail("pop index out of range"),
                }
            }
            "remove" => {
                let v = arg_at(args, 0, method).clone_ref();
                let items = unsafe { list_mut(obj) };
                if let Some(pos) = items.iter().position(|x| deep_eq(x, &v, 0)) {
                    let removed = items.remove(pos);
                    release_tag_payload(removed.tag, removed.payload);
                    release_tag_payload(v.tag, v.payload);
                    Value::none()
                } else {
                    release_tag_payload(v.tag, v.payload);
                    fail("list.remove(x): x not in list")
                }
            }
            "clear" => {
                let items = unsafe { list_mut(obj) };
                for v in items.drain(..) {
                    release_tag_payload(v.tag, v.payload);
                }
                Value::none()
            }
            "reverse" => {
                unsafe { list_mut(obj) }.reverse();
                Value::none()
            }
            "copy" => {
                let items = unsafe { list_ref(obj) }.clone_refs();
                alloc_list(items)
            }
            "index" => {
                let v = arg_at(args, 0, method).clone_ref();
                let items = unsafe { list_ref(obj) };
                let result = match items.iter().position(|x| deep_eq(x, &v, 0)) {
                    Some(pos) => Ok(Value::int(pos as i64)),
                    None => Err("value is not in list"),
                };
                release_tag_payload(v.tag, v.payload);
                match result {
                    Ok(v) => v,
                    Err(msg) => fail(msg),
                }
            }
            "count" => {
                let v = arg_at(args, 0, method).clone_ref();
                let items = unsafe { list_ref(obj) };
                let n = list_like_count(items, &v);
                release_tag_payload(v.tag, v.payload);
                Value::int(n)
            }
            "sort" => {
                // Stable insertion sort using runtime comparison rules.
                let items = unsafe { list_mut(obj) };
                let n = items.len();
                for i in 1..n {
                    let mut j = i;
                    while j > 0 {
                        let ord = cmp_operands(&items[j - 1], &items[j]);
                        if ord == std::cmp::Ordering::Greater {
                            items.swap(j - 1, j);
                            j -= 1;
                        } else {
                            break;
                        }
                    }
                }
                Value::none()
            }
            _ => fail(&format!("Object has no method '{method}'")),
        },
        Tag::Tuple => match method {
            "count" => {
                let v = arg_at(args, 0, method).clone_ref();
                let items = unsafe { tuple_ref(obj) };
                let n = list_like_count(items, &v);
                release_tag_payload(v.tag, v.payload);
                Value::int(n)
            }
            "index" => {
                let v = arg_at(args, 0, method).clone_ref();
                let items = unsafe { tuple_ref(obj) };
                let result = match items.iter().position(|x| deep_eq(x, &v, 0)) {
                    Some(pos) => Ok(Value::int(pos as i64)),
                    None => Err("tuple.index(x): x not in tuple"),
                };
                release_tag_payload(v.tag, v.payload);
                match result {
                    Ok(v) => v,
                    Err(msg) => fail(msg),
                }
            }
            _ => fail(&format!("Object has no method '{method}'")),
        },
        Tag::Dict => match method {
            "keys" => {
                let pairs = unsafe { dict_ref(obj) };
                alloc_list(pairs.iter().map(|(k, _)| k.clone_ref()).collect())
            }
            "values" => {
                let pairs = unsafe { dict_ref(obj) };
                alloc_list(pairs.iter().map(|(_, v)| v.clone_ref()).collect())
            }
            "items" => {
                let pairs = unsafe { dict_ref(obj) };
                let items = pairs
                    .iter()
                    .map(|(k, v)| alloc_tuple(vec![k.clone_ref(), v.clone_ref()]))
                    .collect();
                alloc_list(items)
            }
            "get" => {
                let key = arg_at(args, 0, method).clone_ref();
                let result = {
                    let pairs = unsafe { dict_ref(obj) };
                    match pairs.iter().find(|(k, _)| deep_eq(k, &key, 0)) {
                        Some((_, v)) => v.clone_ref(),
                        None => match args.get(1) {
                            Some(default) => default.clone_ref(),
                            None => Value::none(),
                        },
                    }
                };
                release_tag_payload(key.tag, key.payload);
                result
            }
            "pop" => {
                let key = arg_at(args, 0, method).clone_ref();
                let found = {
                    let pairs = unsafe { dict_mut(obj) };
                    pairs
                        .iter()
                        .position(|(k, _)| deep_eq(k, &key, 0))
                        .map(|pos| pairs.remove(pos))
                };
                let found = match found {
                    Some((k, v)) => {
                        release_tag_payload(k.tag, k.payload);
                        release_tag_payload(key.tag, key.payload);
                        Some(v)
                    }
                    None => None,
                };
                if let Some(v) = found {
                    v
                } else if let Some(default) = args.get(1) {
                    release_tag_payload(key.tag, key.payload);
                    default.clone_ref()
                } else {
                    let rendered = fmt_value(&key, true);
                    release_tag_payload(key.tag, key.payload);
                    fail(&format!("Key not found: {rendered}"))
                }
            }
            "setdefault" => {
                let key = arg_at(args, 0, method).clone_ref();
                require_hashable(&key);
                let default = args.get(1).map(|v| v.clone_ref()).unwrap_or(Value::none());
                let existing = {
                    let pairs = unsafe { dict_ref(obj) };
                    pairs
                        .iter()
                        .find(|(k, _)| deep_eq(k, &key, 0))
                        .map(|(_, v)| v.clone_ref())
                };
                if let Some(v) = existing {
                    release_tag_payload(key.tag, key.payload);
                    release_tag_payload(default.tag, default.payload);
                    v
                } else {
                    unsafe { dict_mut(obj) }.push((key, default.clone_ref()));
                    default
                }
            }
            "popitem" => {
                let pairs = unsafe { dict_mut(obj) };
                match pairs.pop() {
                    Some((k, v)) => {
                        let t = alloc_tuple(vec![k, v]);
                        t
                    }
                    None => fail("popitem(): dictionary is empty"),
                }
            }
            "copy" => {
                let pairs = unsafe { dict_ref(obj) }
                    .iter()
                    .map(|(k, v)| (k.clone_ref(), v.clone_ref()))
                    .collect();
                alloc_dict(pairs)
            }
            "clear" => {
                let pairs = unsafe { dict_mut(obj) };
                for (k, v) in pairs.drain(..) {
                    release_tag_payload(k.tag, k.payload);
                    release_tag_payload(v.tag, v.payload);
                }
                Value::none()
            }
            "update" => {
                let other = arg_at(args, 0, method);
                if other.tag != Tag::Dict {
                    fail("update() argument must be a dict");
                }
                // Copy entries before taking the mutable borrow so
                // `d.update(d)` cannot alias the receiver.
                let other_pairs: Vec<(Value, Value)> = unsafe { dict_ref(other) }
                    .iter()
                    .map(|(k, v)| (k.clone_ref(), v.clone_ref()))
                    .collect();
                let pairs = unsafe { dict_mut(obj) };
                for (k, v) in other_pairs {
                    if let Some(existing) = pairs.iter_mut().find(|(ek, _)| deep_eq(ek, &k, 0)) {
                        release_tag_payload(existing.1.tag, existing.1.payload);
                        existing.1 = v;
                        release_tag_payload(k.tag, k.payload);
                    } else {
                        pairs.push((k, v));
                    }
                }
                Value::none()
            }
            _ => fail(&format!("Object has no method '{method}'")),
        },
        Tag::Set => match method {
            "add" => {
                let v = arg_at(args, 0, method).clone_ref();
                require_hashable(&v);
                let items = unsafe { set_ref(obj) };
                let exists = items.iter().any(|x| deep_eq(x, &v, 0));
                if exists {
                    release_tag_payload(v.tag, v.payload);
                } else {
                    unsafe { set_mut(obj) }.push(v);
                }
                Value::none()
            }
            "remove" | "discard" => {
                let v = arg_at(args, 0, method).clone_ref();
                let items = unsafe { set_mut(obj) };
                let pos = items.iter().position(|x| deep_eq(x, &v, 0));
                release_tag_payload(v.tag, v.payload);
                if let Some(pos) = pos {
                    let removed = items.remove(pos);
                    release_tag_payload(removed.tag, removed.payload);
                    Value::none()
                } else if method == "remove" {
                    fail("set element not found")
                } else {
                    Value::none()
                }
            }
            "pop" => {
                let items = unsafe { set_mut(obj) };
                match items.pop() {
                    Some(v) => v,
                    None => fail("pop from an empty set"),
                }
            }
            "copy" => {
                let items = unsafe { set_ref(obj) }.clone_refs();
                alloc_set(items)
            }
            "clear" => {
                let items = unsafe { set_mut(obj) };
                for v in items.drain(..) {
                    release_tag_payload(v.tag, v.payload);
                }
                Value::none()
            }
            "union" | "intersection" | "difference" | "symmetric_difference" => {
                let mut out: Vec<Value> = unsafe { set_ref(obj) }.clone_refs();
                let mut others: Vec<Vec<Value>> = Vec::new();
                for a in args {
                    others.push(collection_to_vec(a));
                }
                match method {
                    "union" => {
                        for other in others.drain(..) {
                            for v in other {
                                if out.iter().any(|x| deep_eq(x, &v, 0)) {
                                    release_tag_payload(v.tag, v.payload);
                                } else {
                                    out.push(v);
                                }
                            }
                        }
                    }
                    "intersection" => {
                        let before = std::mem::take(&mut out);
                        for v in before {
                            let keep = others.iter().all(|o| o.iter().any(|x| deep_eq(x, &v, 0)));
                            if keep {
                                out.push(v);
                            } else {
                                release_tag_payload(v.tag, v.payload);
                            }
                        }
                    }
                    "difference" => {
                        let before = std::mem::take(&mut out);
                        for v in before {
                            let remove = others.iter().any(|o| o.iter().any(|x| deep_eq(x, &v, 0)));
                            if remove {
                                release_tag_payload(v.tag, v.payload);
                            } else {
                                out.push(v);
                            }
                        }
                    }
                    _ => {
                        let mut other = if others.is_empty() {
                            Vec::new()
                        } else {
                            others.remove(0)
                        };
                        let mut result: Vec<Value> = Vec::new();
                        for v in std::mem::take(&mut out) {
                            if other.iter().any(|x| deep_eq(x, &v, 0)) {
                                release_tag_payload(v.tag, v.payload);
                            } else {
                                result.push(v);
                            }
                        }
                        for v in other.drain(..) {
                            let in_self = unsafe { set_ref(obj) }.iter().any(|x| deep_eq(x, &v, 0));
                            if in_self {
                                release_tag_payload(v.tag, v.payload);
                            } else {
                                result.push(v);
                            }
                        }
                        out = result;
                    }
                }
                // Release any other-iterable values not transferred to `out`.
                for other in others {
                    for v in other {
                        release_tag_payload(v.tag, v.payload);
                    }
                }
                alloc_set(out)
            }
            "issubset" | "issuperset" => {
                let other = collection_to_vec(arg_at(args, 0, method));
                let this = unsafe { set_ref(obj) };
                let result = if method == "issubset" {
                    this.iter().all(|v| other.iter().any(|x| deep_eq(x, v, 0)))
                } else {
                    other.iter().all(|v| this.iter().any(|x| deep_eq(x, v, 0)))
                };
                for v in other {
                    release_tag_payload(v.tag, v.payload);
                }
                Value::boolean(result)
            }
            "update" => {
                let mut others: Vec<Vec<Value>> = Vec::new();
                for a in args {
                    others.push(collection_to_vec(a));
                }
                for other in others {
                    for v in other {
                        let exists = unsafe { set_ref(obj) }.iter().any(|x| deep_eq(x, &v, 0));
                        if exists {
                            release_tag_payload(v.tag, v.payload);
                        } else {
                            unsafe { set_mut(obj) }.push(v);
                        }
                    }
                }
                Value::none()
            }
            _ => fail(&format!("Object has no method '{method}'")),
        },
        Tag::File => match method {
            "read" => {
                let hf = unsafe { &mut *(obj.payload as *mut HeapFile) };
                match hf.file.as_mut() {
                    Some(f) => {
                        let mut s = String::new();
                        if let Err(e) = f.read_to_string(&mut s) {
                            fail(&format!("read failed: {e}"));
                        }
                        alloc_str(s)
                    }
                    None => fail("I/O operation on closed file"),
                }
            }
            "write" => {
                let data = need_str(arg_at(args, 0, method), "write() argument");
                let hf = unsafe { &mut *(obj.payload as *mut HeapFile) };
                match hf.file.as_mut() {
                    Some(f) => {
                        if let Err(e) = f.write_all(data.as_bytes()) {
                            fail(&format!("write failed: {e}"));
                        }
                        Value::int(data.len() as i64)
                    }
                    None => fail("I/O operation on closed file"),
                }
            }
            "close" => {
                let hf = unsafe { &mut *(obj.payload as *mut HeapFile) };
                hf.file = None;
                Value::none()
            }
            _ => fail(&format!("Object has no method '{method}'")),
        },
        other => fail(&format!(
            "Object of type {} has no method '{method}'",
            other.type_name()
        )),
    }
}

#[no_mangle]
pub extern "C" fn lip_method_call(
    obj: *mut Value,
    name: *const c_char,
    n: c_int,
    args: *const *mut Value,
) -> *mut Value {
    if obj.is_null() || name.is_null() {
        fail("missing operand for method call");
    }
    let obj = unsafe { &*obj };
    let name = unsafe {
        std::ffi::CStr::from_ptr(name)
            .to_str()
            .unwrap_or("")
            .to_string()
    };
    let vals = unsafe { args_slice(n, args) };
    wrap(method_call(obj, &name, &vals))
}

// ---- I/O builtins ----

#[no_mangle]
pub extern "C" fn lip_input(prompt: *mut Value) -> *mut Value {
    let prompt = if prompt.is_null() {
        None
    } else {
        let v = unsafe { &*prompt };
        if v.tag == Tag::None {
            None
        } else {
            Some(fmt_value(v, false))
        }
    };
    if let Some(p) = prompt {
        print!("{p}");
        let _ = std::io::stdout().flush();
    }
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        fail("input failed");
    }
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    wrap(alloc_str(line))
}

#[no_mangle]
pub extern "C" fn lip_open(name: *mut Value, mode: *mut Value) -> *mut Value {
    if name.is_null() {
        fail("open() filename must be a string");
    }
    let name = unsafe { &*name };
    let path = match name.tag {
        Tag::String | Tag::StaticString => unsafe { str_ref(name) }.to_string(),
        _ => fail("open() filename must be a string"),
    };
    let mode = if mode.is_null() {
        "r".to_string()
    } else {
        let m = unsafe { &*mode };
        if m.tag == Tag::None {
            "r".to_string()
        } else {
            need_str(m, "open() mode").to_string()
        }
    };
    let result = match mode.as_str() {
        "r" | "rb" => OpenOptions::new().read(true).open(&path),
        "w" | "wb" => OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path),
        "a" | "ab" => OpenOptions::new()
            .write(true)
            .create(true)
            .append(true)
            .open(&path),
        "r+" | "r+b" | "rb+" => OpenOptions::new().read(true).write(true).open(&path),
        "w+" | "w+b" | "wb+" => OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path),
        "a+" | "a+b" | "ab+" => OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .append(true)
            .open(&path),
        _ => fail(&format!("invalid open() mode: '{mode}'")),
    };
    match result {
        Ok(f) => wrap(alloc_file(f)),
        Err(e) => fail(&format!("cannot open '{path}': {e}")),
    }
}

// Suppress unused helper warning in case future code paths use it.
#[allow(dead_code)]
fn _unused_eq(a: &Value, b: &Value) -> bool {
    unordered_eq_mixed(a, b)
}
