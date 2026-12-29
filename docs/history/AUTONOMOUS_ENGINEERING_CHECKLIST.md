# Autonomous Engineering Checklist

## Phase 9.3 — Completed

| Task | Status | Evidence |
|------|--------|----------|
| Collection literal codegen (List, Dict, Set, Tuple) | Done | codegen.rs lines 869-1162 |
| Tag/payload extraction for %Value | Done | All collection exprs use extractvalue |
| Duplicate IR emission removed | Done | item_irs emitted once before lip_*_create |
| Indexing codegen | Done | Expr::Index lines 1163-1218 |
| Slicing codegen | Done | Expr::Slice lines 1220-1353 |
| Function-scope cleanup | Done | emit_scope_cleanup in FuncDef (~line 2841) |
| Top-level program scope cleanup | Done | finish() line ~2914 |
| 95 Rust tests pass | Done | cargo test (77 original + 18 new) |
| 119 Python tests pass | Done | python3 test_lipogram.py |
| Build successful | Done | cargo build |
| Formatting clean | Done | cargo fmt |

## Bugs Fixed in This Session

| Bug | Fix | Status |
|-----|-----|--------|
| Array store stored slot address instead of item pointer | Changed `_ptr` to `ptr` in store instruction | Done |
| `lip_value_from_struct` didn't handle tags 5-8 (List/Dict/Set/Tuple) | Added cases for tags 5-8 | Done |
| `lip_index`/`lip_slice` released temp pointers BEFORE use (use-after-free) | Moved release calls after runtime call | Done |
| `lip_slice` checked null pointers but codegen passes `lip_value_none()` | Check `tag == Tag::None` instead of null | Done |
| Parser `parse_slice` consumed `:` twice (caller + callee) | Removed `self.advance()` from `parse_slice` | Done |
| `lip_release` freed String payloads causing use-after-free when codegen extracts payload first | Removed payload free from `lip_release` | Done |
| Item pointers from `lip_value_from_struct` never released after `lip_*_create` | Added release calls after each `lip_*_create` | Done |
| `lip_dict_create`/`lip_set_create`/`lip_tuple_create` cloned raw pointers instead of Values | Changed to `(**v).clone()` | Done |
| Collection `fmt` showed tag name instead of contents | Implemented recursive formatting for List/Dict/Set/Tuple | Done |
| String literals not deduplicated, causing dict key lookup to fail | Deduplicate in `add_string()` | Done |
| Generic call path passed `%Value` as `i64` to `lip_value_from_struct` | Extract tag/payload before calling | Done |
| Call codegen stored slot address into itself (same `_ptr` bug) | Changed `_ptr` to `ptr` | Done |
| User-defined function calls generated calls to non-existent `@{name}_call` | Generate `_call` wrapper functions | Done |
| Generic binop `lstr` path hardcoded tag `4` instead of using actual tags | (Functionally correct since both operands are strings) | Left as-is |

## Regression Tests Added (18 new)

| Test | Status |
|------|--------|
| integration_list_literal_and_len | Pass |
| integration_list_indexing | Pass |
| integration_list_negative_indexing | Pass |
| integration_list_slicing | Pass |
| integration_empty_list | Pass |
| integration_nested_list | Pass |
| integration_dict_literal_and_len | Pass |
| integration_dict_indexing | Pass |
| integration_empty_dict | Pass |
| integration_set_literal_and_len | Pass |
| integration_empty_set | Pass |
| integration_tuple_literal_and_len | Pass |
| integration_tuple_indexing | Pass |
| integration_string_indexing | Pass |
| integration_string_slicing | Pass |
| integration_string_concat | Pass |
| integration_string_len | Pass |
| integration_collection_reassignment | Pass |

## Verified Working (Manual Tests)

| Test | Source | Output |
|------|--------|--------|
| All collection types | `print([1,2,3])`, `print({"a":1})`, `print({1,2})`, `print((1,2))` | Proper formatting |
| List indexing/negative/slicing | `x[0]`, `x[-1]`, `x[1:4]` | Correct values |
| String indexing/negative/slicing | `s[0]`, `s[-1]`, `s[1:4]` | Correct values |
| String concat/len | `"Hello " + "World"`, `len("test")` | Correct values |
| Dict indexing | `d["a"]` | Correct value (was `none` before fix) |
| User-defined functions | `func add_one(n): return n+1`, `func fact(n): ...` | Correct values |
| Function returning collections | `func get_list(): return [1,2,3]` | Correct values |
| Nested collections | `[[1,2],[3,4]]` | Correct values |

## Known Issues / Pre-Existing

| Issue | Status | Notes |
|-------|--------|-------|
| Deep equality for collections | PENDING | `lip_eq` returns false for separate instances |
| Memory leaks on break/continue | PENDING (pre-existing) | |
| 95 total Rust tests | PASS | 77 original + 18 new |

## Next Steps

1. Deep equality for collections in `lip_eq`
2. Memory ownership audit for break/continue paths
3. Feature support matrix
4. Lexer/parser/semantic audit
5. CLI audit
6. Documentation audit
7. Build from clean checkout verification
8. Release notes
