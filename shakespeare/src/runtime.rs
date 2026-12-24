//! Custom Lipogram runtime: dynamic values and built-in operations,
//! exposed to compiled Lipogram code through a C ABI.
//!
//! Values are reference-counted. Constructors return Value* with ref_count=1.
//! Callers must call lip_release when done with a Value*.

use std::os::raw::{c_char, c_double, c_int};

#[repr(C)]
#[derive(Copy, Clone, PartialEq)]
pub enum Tag {
    Int = 0,
    Decimal = 1,
    Bool = 2,
    None = 3,
    String = 4,
}

#[repr(C)]
pub struct Value {
    ref_count: usize,
    tag: Tag,
    payload: u64,
    owns_payload: bool,
}

impl Value {
    fn int(n: i64) -> Self {
        Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: n as u64,
            owns_payload: false,
        }
    }
    fn decimal(d: f64) -> Self {
        Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: d.to_bits(),
            owns_payload: false,
        }
    }
    fn bool(b: bool) -> Self {
        Value {
            ref_count: 1,
            tag: Tag::Bool,
            payload: if b { 1 } else { 0 } as u64,
            owns_payload: false,
        }
    }
    fn none() -> Self {
        Value {
            ref_count: 1,
            tag: Tag::None,
            payload: 0,
            owns_payload: false,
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

    fn fmt(&self) -> String {
        match self.tag {
            Tag::Int => format!("{}", self.as_i64()),
            Tag::Decimal => fmt_decimal(self.as_f64()),
            Tag::Bool => {
                if self.as_bool() {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Tag::None => "none".to_string(),
            Tag::String => unsafe {
                if self.payload == 0 {
                    "".to_string()
                } else {
                    std::ffi::CStr::from_ptr(self.payload as *const c_char)
                        .to_string_lossy()
                        .into_owned()
                }
            },
        }
    }

    fn is_truthy(&self) -> bool {
        match self.tag {
            Tag::Int => self.payload != 0,
            Tag::Decimal => self.as_f64() != 0.0,
            Tag::Bool => self.as_bool(),
            Tag::None => false,
            Tag::String => self.payload != 0,
        }
    }
}

/// Format a Decimal value matching Python's str() behavior.
/// Whole numbers include .0 (e.g., 13.0 → "13.0", not "13").
fn fmt_decimal(d: f64) -> String {
    let s = format!("{}", d);
    if s.contains('.')
        || s.contains('e')
        || s.contains('E')
        || s.contains("inf")
        || s.contains("nan")
    {
        s
    } else {
        format!("{}.0", s)
    }
}

// ---- Constructors ----

#[no_mangle]
pub extern "C" fn lip_value_int(n: i64) -> *mut Value {
    Box::into_raw(Box::new(Value::int(n)))
}

#[no_mangle]
pub extern "C" fn lip_value_decimal(d: c_double) -> *mut Value {
    Box::into_raw(Box::new(Value::decimal(d)))
}

#[no_mangle]
pub extern "C" fn lip_value_bool(b: c_int) -> *mut Value {
    Box::into_raw(Box::new(Value::bool(b != 0)))
}

#[no_mangle]
pub extern "C" fn lip_value_none() -> *mut Value {
    Box::into_raw(Box::new(Value::none()))
}

// ---- Convert {i8, i64} struct to/from i8* pointer (for codegen boundary) ----

/// Create a heap Value from tag + payload. Used when codegen has a {i8, i64}
/// value but needs to pass an i8* to a runtime function.
#[no_mangle]
pub extern "C" fn lip_value_from_struct(tag: c_int, payload: i64) -> *mut Value {
    let t = match tag {
        0 => Tag::Int,
        1 => Tag::Decimal,
        2 => Tag::Bool,
        3 => Tag::None,
        4 => Tag::String,
        _ => Tag::None,
    };
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: t,
        payload: payload as u64,
        owns_payload: false,
    }))
}

/// Extract tag from an i8* Value pointer. Returns i8.
#[no_mangle]
pub extern "C" fn lip_value_extract_tag(v: *mut Value) -> c_int {
    if v.is_null() {
        return 3;
    } // None
    unsafe { (*v).tag as c_int }
}

/// Extract payload from an i8* Value pointer. Returns i64.
#[no_mangle]
pub extern "C" fn lip_value_extract_payload(v: *mut Value) -> i64 {
    if v.is_null() {
        return 0;
    }
    unsafe { (*v).payload as i64 }
}

#[no_mangle]
pub extern "C" fn lip_value_string(s: *const c_char) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::String,
        payload: s as u64,
        owns_payload: false,
    }))
}

// ---- Comparisons ----

fn cmp(op: &str, a: &Value, b: &Value) -> bool {
    match op {
        "eq" => match (a.tag, b.tag) {
            (Tag::Int, Tag::Int) => a.as_i64() == b.as_i64(),
            (Tag::Decimal, Tag::Decimal) => a.as_f64() == b.as_f64(),
            (Tag::Bool, Tag::Bool) => a.as_bool() == b.as_bool(),
            (Tag::None, Tag::None) => true,
            _ => false,
        },
        "ne" => !cmp("eq", a, b),
        "lt" => match (a.tag, b.tag) {
            (Tag::Int, Tag::Int) => a.as_i64() < b.as_i64(),
            (Tag::Decimal, Tag::Decimal) => a.as_f64() < b.as_f64(),
            _ => false,
        },
        "le" => match (a.tag, b.tag) {
            (Tag::Int, Tag::Int) => a.as_i64() <= b.as_i64(),
            (Tag::Decimal, Tag::Decimal) => a.as_f64() <= b.as_f64(),
            _ => false,
        },
        "gt" => match (a.tag, b.tag) {
            (Tag::Int, Tag::Int) => a.as_i64() > b.as_i64(),
            (Tag::Decimal, Tag::Decimal) => a.as_f64() > b.as_f64(),
            _ => false,
        },
        "ge" => match (a.tag, b.tag) {
            (Tag::Int, Tag::Int) => a.as_i64() >= b.as_i64(),
            (Tag::Decimal, Tag::Decimal) => a.as_f64() >= b.as_f64(),
            _ => false,
        },
        _ => false,
    }
}

#[no_mangle]
pub extern "C" fn lip_eq(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: cmp("eq", unsafe { &*a }, unsafe { &*b }) as usize as u64,
        owns_payload: false,
    }))
}
#[no_mangle]
pub extern "C" fn lip_ne(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: cmp("ne", unsafe { &*a }, unsafe { &*b }) as usize as u64,
        owns_payload: false,
    }))
}
#[no_mangle]
pub extern "C" fn lip_lt(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: cmp("lt", unsafe { &*a }, unsafe { &*b }) as usize as u64,
        owns_payload: false,
    }))
}
#[no_mangle]
pub extern "C" fn lip_le(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: cmp("le", unsafe { &*a }, unsafe { &*b }) as usize as u64,
        owns_payload: false,
    }))
}
#[no_mangle]
pub extern "C" fn lip_gt(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: cmp("gt", unsafe { &*a }, unsafe { &*b }) as usize as u64,
        owns_payload: false,
    }))
}
#[no_mangle]
pub extern "C" fn lip_ge(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: cmp("ge", unsafe { &*a }, unsafe { &*b }) as usize as u64,
        owns_payload: false,
    }))
}

// ---- Logical ----

#[no_mangle]
pub extern "C" fn lip_and(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: (unsafe { &*a }.is_truthy() && unsafe { &*b }.is_truthy()) as usize as u64,
        owns_payload: false,
    }))
}
#[no_mangle]
pub extern "C" fn lip_or(a: *mut Value, b: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: (unsafe { &*a }.is_truthy() || unsafe { &*b }.is_truthy()) as usize as u64,
        owns_payload: false,
    }))
}

#[no_mangle]
pub extern "C" fn lip_not(v: *mut Value) -> *mut Value {
    Box::into_raw(Box::new(Value {
        ref_count: 1,
        tag: Tag::Bool,
        payload: (!unsafe { &*v }.is_truthy()) as usize as u64,
        owns_payload: false,
    }))
}

// ---- Truthiness (for branching) ----

#[no_mangle]
pub extern "C" fn lip_is_truthy(v: *mut Value) -> c_int {
    if v.is_null() {
        0
    } else {
        unsafe { &*v }.is_truthy() as c_int
    }
}

// ---- Arithmetic ----

fn binop(a: &Value, b: &Value, op: &str) -> *mut Value {
    let (at, bt) = (a.tag, b.tag);
    let result = match (op, at, bt) {
        ("add", Tag::Int, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: (a.as_i64() + b.as_i64()) as u64,
            owns_payload: false,
        },
        ("add", Tag::Decimal, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() + b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("add", Tag::Int, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_i64() as f64 + b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("add", Tag::Decimal, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() + b.as_i64() as f64).to_bits(),
            owns_payload: false,
        },
        ("add", Tag::String, Tag::String) => {
            let s1 =
                unsafe { std::ffi::CStr::from_ptr(a.payload as *const c_char) }.to_string_lossy();
            let s2 =
                unsafe { std::ffi::CStr::from_ptr(b.payload as *const c_char) }.to_string_lossy();
            let combined = format!("{s1}{s2}");
            let c_str = std::ffi::CString::new(combined.as_str()).unwrap();
            let ptr = c_str.into_raw();
            Value {
                ref_count: 1,
                tag: Tag::String,
                payload: ptr as u64,
                owns_payload: true,
            }
        }
        ("sub", Tag::Int, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: (a.as_i64() - b.as_i64()) as u64,
            owns_payload: false,
        },
        ("sub", Tag::Decimal, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() - b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("sub", Tag::Int, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_i64() as f64 - b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("sub", Tag::Decimal, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() - b.as_i64() as f64).to_bits(),
            owns_payload: false,
        },
        ("mul", Tag::Int, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: (a.as_i64() * b.as_i64()) as u64,
            owns_payload: false,
        },
        ("mul", Tag::Decimal, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() * b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("mul", Tag::Int, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_i64() as f64 * b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("mul", Tag::Decimal, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() * b.as_i64() as f64).to_bits(),
            owns_payload: false,
        },
        ("div", Tag::Int, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_i64() as f64 / b.as_i64() as f64).to_bits(),
            owns_payload: false,
        },
        ("div", Tag::Decimal, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() / b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("div", Tag::Int, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_i64() as f64 / b.as_f64()).to_bits(),
            owns_payload: false,
        },
        ("div", Tag::Decimal, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (a.as_f64() / b.as_i64() as f64).to_bits(),
            owns_payload: false,
        },
        ("mod", Tag::Int, Tag::Int) => {
            // Python int modulo: a - floor(a / b) * b
            let ratio = a.as_i64() as f64 / b.as_i64() as f64;
            let floor_ratio = ratio.floor() as i64;
            let result = a.as_i64() - floor_ratio * b.as_i64();
            Value {
                ref_count: 1,
                tag: Tag::Int,
                payload: result as u64,
                owns_payload: false,
            }
        }
        ("mod", Tag::Decimal, Tag::Decimal) => {
            // Python float modulo: a - floor(a / b) * b
            let result = a.as_f64() - (a.as_f64() / b.as_f64()).floor() * b.as_f64();
            Value {
                ref_count: 1,
                tag: Tag::Decimal,
                payload: result.to_bits(),
                owns_payload: false,
            }
        }
        ("pow", Tag::Int, Tag::Int) => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: a.as_i64().pow(b.as_i64() as u32) as u64,
            owns_payload: false,
        },
        ("pow", Tag::Decimal, Tag::Decimal) => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: a.as_f64().powf(b.as_f64()).to_bits(),
            owns_payload: false,
        },
        _ => Value {
            ref_count: 1,
            tag: Tag::None,
            payload: 0,
            owns_payload: false,
        },
    };
    Box::into_raw(Box::new(result))
}

#[no_mangle]
pub extern "C" fn lip_add(a: *mut Value, b: *mut Value) -> *mut Value {
    binop(unsafe { &*a }, unsafe { &*b }, "add")
}
#[no_mangle]
pub extern "C" fn lip_sub(a: *mut Value, b: *mut Value) -> *mut Value {
    binop(unsafe { &*a }, unsafe { &*b }, "sub")
}
#[no_mangle]
pub extern "C" fn lip_mul(a: *mut Value, b: *mut Value) -> *mut Value {
    binop(unsafe { &*a }, unsafe { &*b }, "mul")
}
#[no_mangle]
pub extern "C" fn lip_div(a: *mut Value, b: *mut Value) -> *mut Value {
    binop(unsafe { &*a }, unsafe { &*b }, "div")
}
#[no_mangle]
pub extern "C" fn lip_mod(a: *mut Value, b: *mut Value) -> *mut Value {
    binop(unsafe { &*a }, unsafe { &*b }, "mod")
}
#[no_mangle]
pub extern "C" fn lip_pow(a: *mut Value, b: *mut Value) -> *mut Value {
    binop(unsafe { &*a }, unsafe { &*b }, "pow")
}
// ---- Unary negation ----

#[no_mangle]
pub extern "C" fn lip_neg(v: *mut Value) -> *mut Value {
    if v.is_null() {
        return Box::into_raw(Box::new(Value {
            ref_count: 1,
            tag: Tag::None,
            payload: 0,
            owns_payload: false,
        }));
    }
    let val = unsafe { &*v };
    let result = match val.tag {
        Tag::Int => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: (-val.as_i64()) as u64,
            owns_payload: false,
        },
        Tag::Decimal => Value {
            ref_count: 1,
            tag: Tag::Decimal,
            payload: (-val.as_f64()).to_bits(),
            owns_payload: false,
        },
        _ => Value {
            ref_count: 1,
            tag: Tag::None,
            payload: 0,
            owns_payload: false,
        },
    };
    Box::into_raw(Box::new(result))
}

// ---- len ----

#[no_mangle]
pub extern "C" fn lip_len(v: *mut Value) -> *mut Value {
    if v.is_null() {
        return Box::into_raw(Box::new(Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: 0,
            owns_payload: false,
        }));
    }
    let val = unsafe { &*v };
    let result = match val.tag {
        Tag::String => {
            let s =
                unsafe { std::ffi::CStr::from_ptr(val.payload as *const c_char) }.to_string_lossy();
            Value {
                ref_count: 1,
                tag: Tag::Int,
                payload: s.len() as u64,
                owns_payload: false,
            }
        }
        Tag::Int => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: 1,
            owns_payload: false,
        },
        Tag::Decimal => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: 1,
            owns_payload: false,
        },
        Tag::Bool => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: 1,
            owns_payload: false,
        },
        Tag::None => Value {
            ref_count: 1,
            tag: Tag::Int,
            payload: 0,
            owns_payload: false,
        },
    };
    Box::into_raw(Box::new(result))
}

// ---- Printing ----

#[no_mangle]
pub extern "C" fn lip_print(v: *mut Value) {
    if v.is_null() {
        return;
    }
    let value = unsafe { &*v };
    print!("{}", value.fmt());
}

#[no_mangle]
pub extern "C" fn lip_println() {
    println!();
}

// ---- Reference counting ----

#[no_mangle]
pub extern "C" fn lip_retain(v: *mut Value) {
    if v.is_null() {
        return;
    }
    unsafe { &mut *(v) }.ref_count += 1;
}

#[no_mangle]
pub extern "C" fn lip_release(v: *mut Value) {
    if v.is_null() {
        return;
    }
    unsafe {
        let val = &mut *v;
        val.ref_count -= 1;
        if val.ref_count == 0 {
            if val.tag == Tag::String && val.owns_payload && val.payload != 0 {
                let _ = std::ffi::CString::from_raw(val.payload as *mut c_char);
            }
            drop(Box::from_raw(v));
        }
    }
}
