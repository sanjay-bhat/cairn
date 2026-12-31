//! What compiled code relies on: functions the host provides (imports), small Wasm helpers
//! for checked arithmetic, and the JavaScript loader that runs a module.

use super::{Body, Sig};
use wasm_encoder::{BlockType, HeapType, Instruction as I, RefType, ValType};

/// Functions the host provides. Strings use JS String Builtins (`wasm:js-string`), which
/// engines implement natively; the loader supplies the same functions in JavaScript for
/// engines that don't, so a module runs either way (decision 0006).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Import {
    Print,
    Write,
    Panic,
    /// A `?` in the entry file's statements met an `Err` or a `None` (decision 0094): the
    /// program ends, reported as an error.
    Ended,
    /// A step was taken with none left (decision 0093): the program stops.
    StepsSpent,
    Trap,
    IntToString,
    LongToString,
    FloatToString,
    DoubleToString,
    Fmod,
    Concat,
    Equals,
    Compare,
    Length,
    /// A string as a Cairn literal: quoted, with `"`, `\\` and control characters escaped.
    Quote,
    // String methods (`codegen/strings.rs`), done by the host's own string functions.
    StrContains,
    StrStartsWith,
    StrEndsWith,
    StrIndexOf,
    StrUpper,
    StrLower,
    StrTrim,
    StrTrimStart,
    StrTrimEnd,
    StrReplace,
    StrRepeat,
    StrPadLeft,
    StrPadRight,
    /// `(s, start, end)`: panics if the range is outside the string.
    StrSlice,
    /// `(s, separator, from) -> int`: where the next separator starts, or -1.
    StrSplitNext,
    /// `(number, format)`: `{x:F2}`.
    FormatDouble,
    FormatLong,
    /// `() -> long`: 64 bits nobody outside can predict, for the seed of maps and sets
    /// (decision 0046). Asked for twice, the first time a key is hashed.
    HashSeed,
    Pow,
    Log,
    Exp,
    /// `(text, kind) -> bool`: whether the text is an `int` (0), a `long` (1) or a
    /// `double` (2).
    ParseOk,
    ParseLong,
    ParseDouble,
    /// `(buffer, address, bytes)`: have the block released when the buffer is collected.
    Track,
    /// `(buffer)`: it was freed by hand; forget it.
    Untrack,
    /// `(buffer)`: a buffer the standard library holds inside a value of its own, which a
    /// test isn't asked to free (`Host.Kept`).
    Kept,
    Utf8Length,
    /// `(string) -> bytes`: how long it is in UTF-8, when nothing is written after
    /// (`text.ToBytes().Count`). `Utf8Length` keeps what it encoded for the write.
    Utf8Count,
    /// `(string, address)`: writes its UTF-8 there.
    Utf8Write,
    /// `(address, length) -> string`, or null if the bytes aren't UTF-8.
    Utf8Read,
    /// `(address, length) -> string`: the bytes as text, U+FFFD for what isn't UTF-8
    /// (`Host.TextLossy`, decision 0082).
    HostTextLossy,
    /// `(kind, left, right, offset)`: an `Assert` that didn't hold. Doesn't return.
    AssertFail,
    /// `(index, length)`: "index 5 is out of range for a string of length 3". Doesn't
    /// return.
    StrIndexPanic,
    /// `(s, from) -> int`: where the whole character starting at `from` ends: one unit on,
    /// or two for a surrogate pair. -1 at the end.
    StrRuneNext,
    /// `(s, i) -> int`: the UTF-16 unit at `i`, which the caller has checked is in range.
    CharCodeAt,
    /// `(s, start, end) -> string`, with a range the caller has checked.
    Substring,
    /// `(unit) -> string` of one UTF-16 unit.
    FromCharCode,
    /// `(start, owner) -> task`: runs a start (`codegen/tasks.rs`) on a stack of its own,
    /// owned by `owner`, and gives back the task (decision 0047).
    TaskStart,
    /// `(task, me) -> value`: pauses this stack, task `me`'s, until the task settles, and
    /// gives what it produced, still in its box.
    TaskAwait,
    /// `(me)`: the task being run has finished, said before it returns to the host: one
    /// that neither says so nor pauses has panicked.
    TaskDone,
    /// `(me) -> 1 if task me is being cancelled` (decision 0059), asked after a pause.
    TaskState,
    /// `() -> owner`: a new owner, for the `async` call that starts its first task.
    OwnerOpen,
    /// `(owner, me)`: cancels what the owner still has running and pauses until it has
    /// stopped; the owner is then gone.
    OwnerClose,
    /// `(owner, to)`: hands what the owner still has running to the owner `to`.
    OwnerHand,
    /// `() -> group`: a group of tasks, for `Task.All` and `Task.Race` (decision 0059).
    GroupOpen,
    /// `(group, task)`: adds a task; the first added is number 0.
    GroupAdd,
    /// `(group, me) -> i`: pauses until a task of the group not told yet has finished, and
    /// gives its number; -1 when every one has been told.
    GroupNext,
    /// `(group, i) -> value`: what task `i` produced, in its box.
    GroupValue,
    /// `(group, me)`: cancels the group's tasks still running and pauses until they stop.
    GroupCancel,
    /// `(start, owner) -> stream`: a stream whose producer is the start, run when its first
    /// item is asked for (decision 0060).
    StreamMake,
    /// `(stream, me) -> item`: pauses until the producer yields an item, in its box, or
    /// ends (null).
    StreamNext,
    /// `(item, me)`: the producer's next item; pauses until another is asked for.
    StreamYield,
    /// `(stream, me)`: the stream gives no more; a producer still running is cancelled,
    /// and this pauses until it has stopped.
    StreamClose,
    /// `(me)`: pauses for a moment. A stack that has started many tasks since it last
    /// paused does: each holds on to some of the engine's stack until then (milestone 5's
    /// review).
    TaskBreathe,
    // What an `extern`'s compound values travel as between the module and the loader
    // (decision 0069): plain arrays of numbers, booleans, strings and arrays, which the
    // loader turns into the shapes chapter 7 promises, and back, checking as it goes.
    /// `(n) -> array`: an array of `n` items of its own, each `undefined` (the loader's
    /// `blank`), which `JsSet` then fills: a write to an item an array already has asks
    /// nothing of `Array.prototype` (decision 0068), so it needs no checking, and costs a
    /// small part of defining each item (milestone 7's crossing benchmark).
    JsArrayOf,
    /// `(array, index, value)`: item `index` of an array `JsArrayOf` made.
    JsSet,
    /// `(a, b) -> bool`: whether two host objects are the same one (decision 0085).
    JsSame,
    /// `(array, index) -> value`
    JsAt,
    /// `(array) -> int`
    JsLen,
    /// `(value) -> bool`: whether it is `undefined`, a `None`.
    JsIsUndefined,
    /// `() -> undefined`
    JsUndefined,
    /// The loader's own functions that the standard library's namespaces call as `Host.X`
    /// (`check::std_ns::host`, decision 0077): `() -> i64` nanoseconds of the wall clock and
    /// of the clock that never goes backwards; `(task, i64)` a pause of that many
    /// nanoseconds; `(i32, i32) -> i32` and `() -> f64` from the host's generator.
    HostNowNanos,
    HostMonotonicNanos,
    HostSleep,
    /// `(task, waited for, i64) -> bool`: whether the task finished in time.
    HostFinishes,
    HostRandomInt,
    HostRandomDouble,
    /// `(plain, descriptor) -> string`: a value as JSON text; and `(text, descriptor,
    /// strict) -> plain`: a text read as a value, a `Result` in the plain form (decision
    /// 0078).
    JsonWrite,
    /// The same of a value that may hold a number JSON hasn't got, which is a panic (decision
    /// 0141).
    JsonFinite,
    JsonRead,
    /// `(event) -> bool`: whether a `Log` event is on (decision 0073).
    LogOn,
    /// `(event, message, values, error)`: a log record.
    LogRecord,
    /// `(entry, values)`: `Log.With`'s attributes, added to the task's (decision 0087);
    /// `() -> mark`, how many it has; `(mark)`, back to that many.
    LogWith,
    LogMark,
    LogUnwith,
    JsFromI32,
    JsFromI64,
    JsFromF64,
    JsFromBool,
    JsToI32,
    JsToI64,
    JsToF64,
    JsToBool,
}

/// Why a helper stopped the program. The loader turns the code into a message.
#[derive(Clone, Copy, Debug)]
pub(super) enum TrapCode {
    Overflow = 0,
    Conversion = 1,
}

fn string_type(nullable: bool) -> ValType {
    ValType::Ref(RefType {
        nullable,
        heap_type: HeapType::EXTERN,
    })
}

impl Import {
    pub(super) fn name(self) -> (&'static str, &'static str) {
        match self {
            Import::Print => ("cairn", "print"),
            Import::Write => ("cairn", "write"),
            Import::Panic => ("cairn", "panic"),
            Import::Ended => ("cairn", "ended"),
            Import::StepsSpent => ("cairn", "steps_spent"),
            Import::Trap => ("cairn", "trap"),
            Import::IntToString => ("cairn", "int_to_string"),
            Import::LongToString => ("cairn", "long_to_string"),
            Import::FloatToString => ("cairn", "float_to_string"),
            Import::DoubleToString => ("cairn", "double_to_string"),
            Import::Fmod => ("cairn", "fmod"),
            Import::Quote => ("cairn", "quote"),
            Import::StrContains => ("cairn", "str_contains"),
            Import::StrStartsWith => ("cairn", "str_starts_with"),
            Import::StrEndsWith => ("cairn", "str_ends_with"),
            Import::StrIndexOf => ("cairn", "str_index_of"),
            Import::StrUpper => ("cairn", "str_upper"),
            Import::StrLower => ("cairn", "str_lower"),
            Import::StrTrim => ("cairn", "str_trim"),
            Import::StrTrimStart => ("cairn", "str_trim_start"),
            Import::StrTrimEnd => ("cairn", "str_trim_end"),
            Import::StrReplace => ("cairn", "str_replace"),
            Import::StrRepeat => ("cairn", "str_repeat"),
            Import::StrPadLeft => ("cairn", "str_pad_left"),
            Import::StrPadRight => ("cairn", "str_pad_right"),
            Import::StrSlice => ("cairn", "str_slice"),
            Import::StrSplitNext => ("cairn", "str_split_next"),
            Import::FormatDouble => ("cairn", "format_double"),
            Import::FormatLong => ("cairn", "format_long"),
            Import::HashSeed => ("cairn", "hash_seed"),
            Import::Pow => ("cairn", "pow"),
            Import::LogRecord => ("cairn", "log_record"),
            Import::LogWith => ("cairn", "log_with"),
            Import::LogMark => ("cairn", "log_mark"),
            Import::LogUnwith => ("cairn", "log_unwith"),
            Import::Exp => ("cairn", "exp"),
            Import::ParseOk => ("cairn", "parse_ok"),
            Import::ParseLong => ("cairn", "parse_long"),
            Import::ParseDouble => ("cairn", "parse_double"),
            Import::Track => ("cairn", "track"),
            Import::Untrack => ("cairn", "untrack"),
            Import::Kept => ("cairn", "kept"),
            Import::Utf8Length => ("cairn", "utf8_length"),
            Import::Utf8Count => ("cairn", "utf8_count"),
            Import::Utf8Write => ("cairn", "utf8_write"),
            Import::Utf8Read => ("cairn", "utf8_read"),
            Import::HostTextLossy => ("cairn", "host_text_lossy"),
            Import::AssertFail => ("cairn", "assert_fail"),
            Import::TaskStart => ("cairn", "task_start"),
            Import::TaskAwait => ("cairn", "task_await"),
            Import::TaskDone => ("cairn", "task_done"),
            Import::TaskState => ("cairn", "task_state"),
            Import::OwnerOpen => ("cairn", "owner_open"),
            Import::OwnerClose => ("cairn", "owner_close"),
            Import::OwnerHand => ("cairn", "owner_hand"),
            Import::GroupOpen => ("cairn", "group_open"),
            Import::GroupAdd => ("cairn", "group_add"),
            Import::GroupNext => ("cairn", "group_next"),
            Import::GroupValue => ("cairn", "group_value"),
            Import::GroupCancel => ("cairn", "group_cancel"),
            Import::StreamMake => ("cairn", "stream_make"),
            Import::StreamNext => ("cairn", "stream_next"),
            Import::StreamYield => ("cairn", "stream_yield"),
            Import::StreamClose => ("cairn", "stream_close"),
            Import::TaskBreathe => ("cairn", "task_breathe"),
            Import::JsArrayOf => ("cairn", "js_array_of"),
            Import::JsSet => ("cairn", "js_set"),
            Import::JsSame => ("cairn", "js_same"),
            Import::JsAt => ("cairn", "js_at"),
            Import::JsLen => ("cairn", "js_len"),
            Import::JsIsUndefined => ("cairn", "js_is_undefined"),
            Import::JsUndefined => ("cairn", "js_undefined"),
            Import::HostNowNanos => ("cairn", "host_now_nanos"),
            Import::HostMonotonicNanos => ("cairn", "host_monotonic_nanos"),
            Import::HostSleep => ("cairn", "host_sleep"),
            Import::HostFinishes => ("cairn", "host_finishes"),
            Import::HostRandomInt => ("cairn", "host_random_int"),
            Import::HostRandomDouble => ("cairn", "host_random_double"),
            Import::JsonWrite => ("cairn", "json_write"),
            Import::JsonFinite => ("cairn", "json_finite"),
            Import::JsonRead => ("cairn", "json_read"),
            Import::LogOn => ("cairn", "log_on"),
            Import::Log => ("cairn", "log"),
            Import::JsFromI32 => ("cairn", "js_from_i32"),
            Import::JsFromI64 => ("cairn", "js_from_i64"),
            Import::JsFromF64 => ("cairn", "js_from_f64"),
            Import::JsFromBool => ("cairn", "js_from_bool"),
            Import::JsToI32 => ("cairn", "js_to_i32"),
            Import::JsToI64 => ("cairn", "js_to_i64"),
            Import::JsToF64 => ("cairn", "js_to_f64"),
            Import::JsToBool => ("cairn", "js_to_bool"),
            Import::StrIndexPanic => ("cairn", "str_index_panic"),
            Import::StrRuneNext => ("cairn", "str_rune_next"),
            Import::CharCodeAt => ("wasm:js-string", "charCodeAt"),
            Import::Substring => ("wasm:js-string", "substring"),
            Import::FromCharCode => ("wasm:js-string", "fromCharCode"),
            Import::Concat => ("wasm:js-string", "concat"),
            Import::Equals => ("wasm:js-string", "equals"),
            Import::Compare => ("wasm:js-string", "compare"),
            Import::Length => ("wasm:js-string", "length"),
        }
    }

    /// The signatures of the `wasm:js-string` functions are fixed by the JS String Builtins
    /// proposal; an import with any other type isn't recognised as the builtin.
    pub(super) fn sig(self) -> Sig {
        let s = string_type(true);
        match self {
            Import::TaskStart => (
                vec![super::tasks::ANYREF, ValType::I32],
                vec![ValType::EXTERNREF],
            ),
            Import::TaskAwait => (
                vec![ValType::EXTERNREF, ValType::I32],
                vec![super::tasks::ANYREF],
            ),
            Import::TaskDone => (vec![ValType::I32], vec![]),
            Import::TaskState => (vec![ValType::I32], vec![ValType::I32]),
            Import::OwnerOpen => (vec![], vec![ValType::I32]),
            Import::OwnerClose => (vec![ValType::I32, ValType::I32], vec![]),
            Import::OwnerHand => (vec![ValType::I32, ValType::I32], vec![]),
            Import::GroupOpen => (vec![], vec![ValType::EXTERNREF]),
            Import::GroupAdd => (vec![ValType::EXTERNREF, ValType::EXTERNREF], vec![]),
            Import::GroupNext => (vec![ValType::EXTERNREF, ValType::I32], vec![ValType::I32]),
            Import::GroupValue => (
                vec![ValType::EXTERNREF, ValType::I32],
                vec![super::tasks::ANYREF],
            ),
            Import::GroupCancel => (vec![ValType::EXTERNREF, ValType::I32], vec![]),
            Import::StreamMake => (
                vec![super::tasks::ANYREF, ValType::I32],
                vec![ValType::EXTERNREF],
            ),
            Import::StreamNext => (
                vec![ValType::EXTERNREF, ValType::I32],
                vec![super::tasks::ANYREF],
            ),
            Import::StreamYield => (vec![super::tasks::ANYREF, ValType::I32], vec![]),
            Import::StreamClose => (vec![ValType::EXTERNREF, ValType::I32], vec![]),
            Import::TaskBreathe => (vec![ValType::I32], vec![]),
            Import::JsUndefined => (vec![], vec![ValType::EXTERNREF]),
            Import::JsArrayOf => (vec![ValType::I32], vec![ValType::EXTERNREF]),
            Import::HostNowNanos | Import::HostMonotonicNanos => (vec![], vec![ValType::I64]),
            Import::HostSleep => (vec![ValType::I32, ValType::I64], vec![]),
            Import::HostFinishes => (
                vec![ValType::I32, ValType::EXTERNREF, ValType::I64],
                vec![ValType::I32],
            ),
            Import::HostRandomInt => (vec![ValType::I32, ValType::I32], vec![ValType::I32]),
            Import::HostRandomDouble => (vec![], vec![ValType::F64]),
            Import::JsonWrite | Import::JsonFinite => (
                vec![ValType::EXTERNREF, ValType::I32],
                vec![ValType::EXTERNREF],
            ),
            Import::JsonRead => (
                vec![ValType::EXTERNREF, ValType::I32, ValType::I32],
                vec![ValType::EXTERNREF],
            ),
            Import::LogOn => (vec![ValType::I32], vec![ValType::I32]),
            Import::LogWith => (vec![ValType::I32, ValType::EXTERNREF], vec![]),
            Import::LogMark => (vec![], vec![ValType::I32]),
            Import::LogUnwith => (vec![ValType::I32], vec![]),
            Import::LogRecord => (
                vec![
                    ValType::I32,
                    ValType::EXTERNREF,
                    ValType::EXTERNREF,
                    ValType::EXTERNREF,
                ],
                vec![],
            ),
            Import::JsSet => (
                vec![ValType::EXTERNREF, ValType::I32, ValType::EXTERNREF],
                vec![],
            ),
            Import::JsSame => (
                vec![ValType::EXTERNREF, ValType::EXTERNREF],
                vec![ValType::I32],
            ),
            Import::JsAt => (
                vec![ValType::EXTERNREF, ValType::I32],
                vec![ValType::EXTERNREF],
            ),
            Import::JsLen | Import::JsIsUndefined | Import::JsToI32 | Import::JsToBool => {
                (vec![ValType::EXTERNREF], vec![ValType::I32])
            }
            Import::JsFromI32 | Import::JsFromBool => {
                (vec![ValType::I32], vec![ValType::EXTERNREF])
            }
            Import::JsFromI64 => (vec![ValType::I64], vec![ValType::EXTERNREF]),
            Import::JsFromF64 => (vec![ValType::F64], vec![ValType::EXTERNREF]),
            Import::JsToI64 => (vec![ValType::EXTERNREF], vec![ValType::I64]),
            Import::JsToF64 => (vec![ValType::EXTERNREF], vec![ValType::F64]),
            Import::Print | Import::Write | Import::Panic | Import::Ended => (vec![s], vec![]),
            Import::Trap => (vec![ValType::I32], vec![]),
            Import::StepsSpent => (vec![], vec![]),
            Import::IntToString => (vec![ValType::I32], vec![s]),
            Import::Quote
            | Import::StrUpper
            | Import::StrLower
            | Import::StrTrim
            | Import::StrTrimStart
            | Import::StrTrimEnd => (vec![s], vec![s]),
            Import::StrContains
            | Import::StrStartsWith
            | Import::StrEndsWith
            | Import::StrIndexOf => (vec![s, s], vec![ValType::I32]),
            Import::StrReplace => (vec![s, s, s], vec![s]),
            Import::StrRepeat | Import::StrPadLeft | Import::StrPadRight => {
                (vec![s, ValType::I32], vec![s])
            }
            Import::StrSlice => (vec![s, ValType::I32, ValType::I32], vec![s]),
            Import::StrSplitNext => (vec![s, s, ValType::I32], vec![ValType::I32]),
            Import::FormatDouble => (vec![ValType::F64, s], vec![s]),
            Import::FormatLong => (vec![ValType::I64, s], vec![s]),
            Import::HashSeed => (vec![], vec![ValType::I64]),
            Import::ParseOk => (vec![s, ValType::I32], vec![ValType::I32]),
            Import::ParseLong => (vec![s], vec![ValType::I64]),
            Import::ParseDouble => (vec![s], vec![ValType::F64]),
            Import::Track => (
                vec![ValType::Ref(RefType::EQREF), ValType::I32, ValType::I32],
                vec![],
            ),
            Import::Untrack | Import::Kept => (vec![ValType::Ref(RefType::EQREF)], vec![]),
            Import::Utf8Length | Import::Utf8Count => (vec![s], vec![ValType::I32]),
            Import::Utf8Write => (vec![s, ValType::I32], vec![]),
            Import::Utf8Read | Import::HostTextLossy => (vec![ValType::I32, ValType::I32], vec![s]),
            Import::AssertFail => (vec![ValType::I32, s, s, ValType::I32], vec![]),
            Import::StrIndexPanic => (vec![ValType::I32, ValType::I32], vec![]),
            Import::StrRuneNext | Import::CharCodeAt => (vec![s, ValType::I32], vec![ValType::I32]),
            Import::Substring => (
                vec![s, ValType::I32, ValType::I32],
                vec![string_type(false)],
            ),
            Import::FromCharCode => (vec![ValType::I32], vec![string_type(false)]),
            Import::LongToString => (vec![ValType::I64], vec![s]),
            Import::FloatToString => (vec![ValType::F32], vec![s]),
            Import::DoubleToString => (vec![ValType::F64], vec![s]),
            Import::Fmod | Import::Pow => (vec![ValType::F64, ValType::F64], vec![ValType::F64]),
            Import::Log | Import::Exp => (vec![ValType::F64], vec![ValType::F64]),
            Import::Concat => (vec![s, s], vec![string_type(false)]),
            Import::Equals | Import::Compare => (vec![s, s], vec![ValType::I32]),
            Import::Length => (vec![s], vec![ValType::I32]),
        }
    }
}

/// Small functions the generated code calls. Engines inline them, and so does `wasm-opt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Helper {
    AddInt,
    SubInt,
    MulInt,
    AddLong,
    SubLong,
    MulLong,
    AddByte,
    SubByte,
    MulByte,
    RemFloat,
    IntToByte,
    LongToByte,
    LongToInt,
}

impl Helper {
    fn name(self) -> &'static str {
        match self {
            Helper::AddInt => "cairn.add_int",
            Helper::SubInt => "cairn.sub_int",
            Helper::MulInt => "cairn.mul_int",
            Helper::AddLong => "cairn.add_long",
            Helper::SubLong => "cairn.sub_long",
            Helper::MulLong => "cairn.mul_long",
            Helper::AddByte => "cairn.add_byte",
            Helper::SubByte => "cairn.sub_byte",
            Helper::MulByte => "cairn.mul_byte",
            Helper::RemFloat => "cairn.rem_float",
            Helper::IntToByte => "cairn.int_to_byte",
            Helper::LongToByte => "cairn.long_to_byte",
            Helper::LongToInt => "cairn.long_to_int",
        }
    }
}

/// The body of a helper. `import` gives the (virtual) index of a host function.
pub(super) fn helper_body(h: Helper, import: &mut dyn FnMut(Import) -> u32) -> Body {
    let trap = |code: TrapCode, import: &mut dyn FnMut(Import) -> u32| {
        vec![
            I::If(BlockType::Empty),
            I::I32Const(code as i32),
            I::Call(import(Import::Trap)),
            I::Unreachable,
            I::End,
        ]
    };
    let (i32x2, i64x2) = (
        vec![ValType::I32, ValType::I32],
        vec![ValType::I64, ValType::I64],
    );
    let (sig, locals, mut code): (Sig, Vec<ValType>, Vec<I<'static>>) = match h {
        // Do it in 64 bits, then check the result fits in 32.
        Helper::AddInt | Helper::SubInt | Helper::MulInt => {
            let op = match h {
                Helper::AddInt => I::I64Add,
                Helper::SubInt => I::I64Sub,
                _ => I::I64Mul,
            };
            let mut code = vec![
                I::LocalGet(0),
                I::I64ExtendI32S,
                I::LocalGet(1),
                I::I64ExtendI32S,
                op,
                I::LocalTee(2),
                I::LocalGet(2),
                I::I32WrapI64,
                I::I64ExtendI32S,
                I::I64Ne,
            ];
            code.extend(trap(TrapCode::Overflow, import));
            code.extend([I::LocalGet(2), I::I32WrapI64]);
            ((i32x2, vec![ValType::I32]), vec![ValType::I64], code)
        }
        // Bytes are 0 to 255 in an i32, so the i32 result can't overflow; check its range.
        Helper::AddByte | Helper::SubByte | Helper::MulByte => {
            let op = match h {
                Helper::AddByte => I::I32Add,
                Helper::SubByte => I::I32Sub,
                _ => I::I32Mul,
            };
            let mut code = vec![
                I::LocalGet(0),
                I::LocalGet(1),
                op,
                I::LocalTee(2),
                I::I32Const(255),
                I::I32GtU,
            ];
            code.extend(trap(TrapCode::Overflow, import));
            code.push(I::LocalGet(2));
            ((i32x2, vec![ValType::I32]), vec![ValType::I32], code)
        }
        // Signed overflow happened when both operands' signs differ from the result's (add),
        // or the operands' signs differ and the result's differs from the first (sub).
        Helper::AddLong | Helper::SubLong => {
            let add = h == Helper::AddLong;
            let mut code = vec![
                I::LocalGet(0),
                I::LocalGet(1),
                if add { I::I64Add } else { I::I64Sub },
                I::LocalSet(2),
            ];
            if add {
                code.extend([
                    I::LocalGet(0),
                    I::LocalGet(2),
                    I::I64Xor,
                    I::LocalGet(1),
                    I::LocalGet(2),
                    I::I64Xor,
                ]);
            } else {
                code.extend([
                    I::LocalGet(0),
                    I::LocalGet(1),
                    I::I64Xor,
                    I::LocalGet(0),
                    I::LocalGet(2),
                    I::I64Xor,
                ]);
            }
            code.extend([I::I64And, I::I64Const(0), I::I64LtS]);
            code.extend(trap(TrapCode::Overflow, import));
            code.push(I::LocalGet(2));
            ((i64x2, vec![ValType::I64]), vec![ValType::I64], code)
        }
        // a * b overflowed unless (a * b) / b == a. Division needs b != 0, and
        // i64::MIN * -1 needs its own check because i64::MIN / -1 traps.
        Helper::MulLong => {
            let mut code = vec![
                I::LocalGet(1),
                I::I64Eqz,
                I::If(BlockType::Empty),
                I::I64Const(0),
                I::Return,
                I::End,
                I::LocalGet(1),
                I::I64Const(-1),
                I::I64Eq,
                I::LocalGet(0),
                I::I64Const(i64::MIN),
                I::I64Eq,
                I::I32And,
            ];
            code.extend(trap(TrapCode::Overflow, import));
            code.extend([
                I::LocalGet(0),
                I::LocalGet(1),
                I::I64Mul,
                I::LocalTee(2),
                I::LocalGet(1),
                I::I64DivS,
                I::LocalGet(0),
                I::I64Ne,
            ]);
            code.extend(trap(TrapCode::Overflow, import));
            code.push(I::LocalGet(2));
            ((i64x2, vec![ValType::I64]), vec![ValType::I64], code)
        }
        // Wasm has no float remainder; fmod of the widened values is exact.
        Helper::RemFloat => (
            (vec![ValType::F32, ValType::F32], vec![ValType::F32]),
            vec![],
            vec![
                I::LocalGet(0),
                I::F64PromoteF32,
                I::LocalGet(1),
                I::F64PromoteF32,
                I::Call(import(Import::Fmod)),
                I::F32DemoteF64,
            ],
        ),
        Helper::IntToByte => {
            let mut code = vec![I::LocalGet(0), I::I32Const(255), I::I32GtU];
            code.extend(trap(TrapCode::Conversion, import));
            code.push(I::LocalGet(0));
            ((vec![ValType::I32], vec![ValType::I32]), vec![], code)
        }
        Helper::LongToByte => {
            let mut code = vec![I::LocalGet(0), I::I64Const(255), I::I64GtU];
            code.extend(trap(TrapCode::Conversion, import));
            code.extend([I::LocalGet(0), I::I32WrapI64]);
            ((vec![ValType::I64], vec![ValType::I32]), vec![], code)
        }
        Helper::LongToInt => {
            let mut code = vec![
                I::LocalGet(0),
                I::LocalGet(0),
                I::I32WrapI64,
                I::I64ExtendI32S,
                I::I64Ne,
            ];
            code.extend(trap(TrapCode::Conversion, import));
            code.extend([I::LocalGet(0), I::I32WrapI64]);
            ((vec![ValType::I64], vec![ValType::I32]), vec![], code)
        }
    };
    code.push(I::End);
    Body {
        sig,
        locals,
        code,
        marks: Vec::new(),
        name: h.name().to_string(),
        type_index: None,
    }
}

/// The loader, with `llm.mjs` read into it where it says `@join llm` (decision 0114). That
/// one is a file of its own, whose `export`s are for `scripts/test-llm.mjs`: joined, its names
/// are the loader's. So is `mcp.mjs` (decision 0127, `tests/host/mcp-server.mjs`), and
/// `files.mjs` (decision 0132, `scripts/test-files.mjs`). `db.mjs` goes in where it says `@join db` (decision 0113), without what it
/// needs only alone and what only `cairn db` uses, and before it, between two `@text` lines, what
/// a process of its own runs (decision 0123): `as_shipped` makes one string of that.
fn whole_loader() -> &'static str {
    static WHOLE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    WHOLE.get_or_init(|| {
        let mut out = String::with_capacity(LOADER.len() + LLM.len() + MCP.len() + FILES.len());
        let files = joined(&without_region(FILES, "files-alone", ""));
        for line in LOADER.lines() {
            let part = if line.starts_with("// @join llm") {
                LLM
            } else if line.starts_with("// @join mcp") {
                MCP
            } else if line.starts_with("// @join files") {
                &files
            } else {
                out.push_str(line);
                out.push('\n');
                continue;
            };
            for line in part.lines() {
                out.push_str(line.strip_prefix("export ").unwrap_or(line));
                out.push('\n');
            }
        }
        let (before, after) = out.split_once("// @join db").expect("the loader joins it");
        let after = after.split_once('\n').map_or("", |(_, after)| after);
        let text = [DB_SQLITE, DB_ENGINE].map(joined).concat();
        format!(
            "{before}// @region db-text: left out with the db region (`loader_js_for`).\n// @text DB_ENGINE\n{text}// @end-text\n// @end db-text\n{}{after}",
            joined(&without_region(DB, "db-alone", ""))
        )
    })
}

const LOADER: &str = include_str!("loader.mjs");
const LLM: &str = include_str!("llm.mjs");
const MCP: &str = include_str!("mcp.mjs");
/// The files' half of the loader (decision 0132), a file of its own too.
const FILES: &str = include_str!("files.mjs");
const DB_SQLITE: &str = include_str!("db-sqlite.mjs");
const DB_ENGINE: &str = include_str!("db-engine.mjs");
const DB: &str = include_str!("db.mjs");
const DB_COMMAND: &str = include_str!("db-command.mjs");

/// The module that is `cairn db migrate`, for Node to read on its standard input: what was
/// `given`, as JSON, and of the database's two files what no program carries.
pub fn db_command(given: &str) -> String {
    let own = DB
        .split_once("// @region db-migrate")
        .and_then(|(_, rest)| rest.split_once('\n'))
        .and_then(|(_, rest)| rest.split_once("// @end db-migrate"))
        .map(|(own, _)| own)
        .expect("`db.mjs` has it");
    let host: String = DB_SQLITE
        .lines()
        .filter(|l| !l.starts_with("export {"))
        .map(|l| format!("{l}\n"))
        .collect();
    format!("const GIVEN = {given};\n{host}{own}{DB_COMMAND}")
}

/// One of the database's files as it is in the loader.
fn joined(src: &str) -> String {
    let own = match src.contains("// @region db-migrate:") {
        true => without_region(src, "db-migrate", ""),
        false => src.to_string(),
    };
    own.lines()
        .filter(|l| !l.starts_with("import {") && !l.starts_with("export {"))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The JavaScript loader for `<name>.wasm`. `cairn build` writes it next to the module as
/// `<name>.mjs`; `node <name>.mjs` runs the program.
pub fn loader_js(wasm_file_name: &str) -> String {
    static SHIPPED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let quoted = crate::diag::json_str(wasm_file_name);
    SHIPPED
        .get_or_init(|| as_shipped(whole_loader()))
        .replace("\"__CAIRN_WASM__\"", &quoted)
}

/// The loader for one module, as `cairn build` writes it: without the parts the module
/// can't reach. A module that never logs has no `cairn.logs` section and imports neither
/// `log_on` nor `log_record`, so the loader's logs (decision 0073) are left out, and a
/// hello world stays within its size budget (decision 0007).
pub fn loader_js_for(wasm_file_name: &str, wasm: &[u8]) -> String {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    // One loader for each set of regions kept, made once.
    type Made = Mutex<HashMap<([bool; 27], [bool; ASKED_FOR.len()]), &'static str>>;
    static MADE: OnceLock<Made> = OnceLock::new();
    // The loader's own modules a standard namespace joined to the program binds.
    let own = super::extern_modules_all(wasm);
    // `Http.Serve`: the server, which writes a log record for each request it answers.
    let serve = own.iter().any(|m| m == "cairn:serve");
    let logs = serve || !super::logs_lines(wasm).is_empty();
    let host = imports_with_prefix(wasm, "host_");
    let json = imports_with_prefix(wasm, "json_");
    // `Std.Ai`'s questions to a model (decision 0114), which go out as `Std.Http`'s requests
    // do, so that part comes along.
    let llm = own.iter().any(|m| m == "cairn:llm");
    // An agent's part of it (decision 0125), an answer read as it is written, and what the
    // questions cost (decision 0135).
    let asks = |what: &str| {
        let line = format!("\"module\":\"cairn:llm\",\"js\":\"{what}\"");
        super::externs_lines(wasm).iter().any(|l| l.contains(&line))
    };
    let (steps, pieces, used) = (asks("step"), asks("pieces"), asks("used"));
    // The loader's own request function, for a module `Std.Http` is joined to.
    let requests = own.iter().any(|m| m == "cairn:http");
    let http = llm || requests;
    // `Std.Crypto`'s hashes and checks (decision 0085).
    let crypto = own.iter().any(|m| m == "cairn:crypto");
    // The keys of its that sign and seal (decision 0150).
    let crypto_keys = crypto
        && super::externs_lines(wasm)
            .iter()
            .any(|l| l.contains("\"module\":\"cairn:crypto\",\"js\":\"key\""));
    // `Std.Dom`'s page kit (decision 0085).
    let dom = own.iter().any(|m| m == "cairn:dom");
    // `Std.Mcp`'s half of the protocol (decision 0127).
    let mcp = own.iter().any(|m| m == "cairn:mcp");
    // `Std.Env`'s settings and secrets (decision 0100).
    let env = own.iter().any(|m| m == "cairn:env");
    // The checks values cross by: for a module's `extern`s, what its logs carry, and JSON.
    let bindings = logs
        || json
        || !super::externs_lines(wasm).is_empty()
        || !super::exports_lines(wasm).is_empty();
    // A stream from JavaScript, and a function lent to it (decision 0085).
    let bound = |what: &str| super::externs_lines(wasm).iter().any(|l| l.contains(what));
    let (streams, lends) = (bound("\"stream\":\""), bound("\"fn\":"));
    // The program's `public` functions, for JavaScript to call (decision 0049).
    let offers = super::exports_lines(wasm)
        .iter()
        .any(|l| l.contains("\"export\":"));
    // `Std.Db`'s database (decision 0113).
    let db = own.iter().any(|m| m == "cairn:db");
    // `Std.Fs`'s files (decision 0132).
    let files = own.iter().any(|m| m == "cairn:files");
    // `args`, and what is piped in (decision 0132).
    let args = own.iter().any(|m| m == "cairn:args");
    let stdin = own.iter().any(|m| m == "cairn:stdin");
    // Tasks waited for together, and streams: a module that has none asks for none of it.
    let groups = imports_with_prefix(wasm, "group_");
    let yields = imports_with_prefix(wasm, "stream_");
    // Packages held to what their lines name (decision 0146).
    let limits = bound("\"limit\":");
    // Buffers, which a host may look at where they are.
    let views = exports_any(wasm, &["cairn.buffer_ptr", "cairn.bytes_new"]);
    // Functions of the loader's that few programs call, each left out where nothing does.
    let asked = ASKED_FOR.map(|(_, names)| imports_any(wasm, names));
    let made = MADE.get_or_init(|| Mutex::new(HashMap::new()));
    let shipped = *made
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry((
            [
                logs, host, json, http, requests, serve, bindings, crypto, crypto_keys, dom, env, llm, steps,
                db, streams, lends, mcp, offers, files, args, stdin, groups, yields, pieces, used,
                views, limits,
            ],
            asked,
        ))
        .or_insert_with(|| {
            let mut src = whole_loader().to_string();
            // What only `cairn test` uses, whose loader is the whole one.
            for region in TEST_REGIONS {
                src = without_region(&src, region, "");
            }
            if !llm {
                // The part itself, and what it needs of the rest.
                for region in LLM_REGIONS {
                    src = without_region(&src, region, "");
                }
            }
            if llm && !steps {
                for region in AGENT_REGIONS {
                    src = without_region(&src, region, "");
                }
            }
            for region in PIECES_REGIONS.iter().filter(|_| llm && !pieces) {
                src = without_region(&src, region, "");
            }
            for region in USED_REGIONS.iter().filter(|_| llm && !used) {
                src = without_region(&src, region, "");
            }
            if !mcp {
                for name in MCP_REGIONS {
                    src = without_region(&src, name, "");
                }
            }
            if !db {
                for region in DB_REGIONS {
                    src = without_region(&src, region, "");
                }
            }
            for ((region, _), _) in ASKED_FOR.iter().zip(asked).filter(|(_, asked)| !asked) {
                src = without_region(&src, region, "");
            }
            // It asks no model and reaches no database, address or file.
            if http || db || files || mcp {
                src = without_region(&src, "calls-none", "");
            } else {
                for region in CALLS_REGIONS {
                    src = without_region(&src, region, "");
                }
            }
            if !files {
                for region in FILES_REGIONS {
                    src = without_region(&src, region, "");
                }
            }
            for region in KEPT_REGIONS.iter().filter(|_| !db && !files) {
                src = without_region(&src, region, "");
            }
            for region in LIMITS_REGIONS.iter().filter(|_| !limits) {
                src = without_region(&src, region, "");
            }
            for region in ARGS_REGIONS.iter().filter(|_| !args) {
                src = without_region(&src, region, "");
            }
            for region in STDIN_REGIONS.iter().filter(|_| !stdin) {
                src = without_region(&src, region, "");
            }
            if !groups {
                src = without_region(&src, "groups", "");
            }
            if !views {
                src = without_region(&src, "views", "");
            }
            if !yields {
                src = without_region(&src, "streams", "");
            }
            if !logs {
                src = without_region(&src, "logs", "const makeLogs = () => ({});");
            }
            if !host {
                src = without_region(
                    &src,
                    "host",
                    "const makeHost = () => ({ imports: {}, timer: () => ({ done: Promise.resolve(), stop() {} }) });",
                );
                src = without_region(&src, "host-wait", "");
            }
            if !json {
                src = without_region(&src, "json", "const makeJson = () => ({});");
            }
            if !http {
                src = without_region(&src, "http", "const OWN_HTTP = null;");
            }
            if http && !requests {
                // A question to a model goes out as one of the host's own: its address and its
                // key are the host's, and no program is told of it but by `Std.Ai`.
                for (region, stub) in HTTP_REGIONS {
                    src = without_region(&src, region, stub);
                }
            }
            if !http && !serve {
                src = without_region(&src, "workerd", "");
            }
            if !dom {
                src = without_region(&src, "dom", "const OWN_DOM = null;");
            }
            if !env {
                src = without_region(&src, "env", "const OWN_ENV = null;");
            }
            if !env && !http && !crypto_keys {
                // Nothing asks for a key, and no answer could hold one.
                src = without_region(
                    &src,
                    "secrets",
                    "const secretRules = () => new Map();",
                );
                for region in MODEL_KEY_REGIONS {
                    src = without_region(&src, region, "");
                }
            }
            if !crypto_keys {
                src = without_region(&src, "crypto-keys", "const cryptoKeys = () => ({});");
            }
            if !crypto {
                src = without_region(&src, "crypto", "const OWN_CRYPTO = null;");
            }
            if !serve {
                src = without_region(
                    &src,
                    "serve",
                    "const OWN_SERVE = null;\nconst makeServer = null;\nconst commandServes = null;",
                );
            }
            // Inside the bindings' part, so before it.
            if !streams {
                for name in STREAM_REGIONS {
                    src = without_region(&src, name, "");
                }
            }
            if !lends {
                src = without_region(&src, "bind-lent", "");
            }
            if !offers {
                for name in OFFER_REGIONS {
                    src = without_region(&src, name, "");
                }
            }
            if !bindings {
                src = without_region(
                    &src,
                    "bindings",
                    "const bindExterns = () => ({ __proto__: null });",
                );
            }
            Box::leak(as_shipped(&src).into_boxed_str())
        });
    let quoted = crate::diag::json_str(wasm_file_name);
    shipped.replace("\"__CAIRN_WASM__\"", &quoted)
}

/// What only a program with a stream from JavaScript has of the bindings.
const STREAM_REGIONS: [&str; 2] = ["bind-streams", "bind-next"];

/// What only a program with a `public` function that JavaScript may call has of them.
const OFFER_REGIONS: [&str; 2] = ["bind-offers", "bind-offered"];

/// What only a program that offers its tools to agents has (decision 0127).
const MCP_REGIONS: [&str; 6] = [
    "mcp",
    "mcp-log",
    "mcp-open",
    "mcp-alone",
    "mcp-given",
    "mcp-over",
];

/// Those only a program with an agent has (decision 0125).
const AGENT_REGIONS: [&str; 2] = ["llm-steps", "llm-step"];

/// The regions of the loader only a module that asks a model has.
const LLM_REGIONS: [&str; 4] = ["llm", "llm-options", "llm-hooks", "llm-keys"];

/// Those only a program has that reads an answer as it is written (decision 0135), and those
/// one has that asks what its questions cost. All are inside the `llm` region.
const PIECES_REGIONS: [&str; 4] = [
    "llm-pieces",
    "llm-pieces-said",
    "llm-pieces-wire",
    "llm-pieces-own",
];
const USED_REGIONS: [&str; 3] = ["llm-used", "llm-used-own", "llm-used-gives"];

/// How the loader learns what the models' keys are called, which goes with the `secrets`
/// region and not with those: a program that asks no model may still read an answer that
/// holds one, or ask for one as a setting (Phase 6's security audit, 6-1).
const MODEL_KEY_REGIONS: [&str; 5] = ["llm-given", "llm-flag", "llm-give", "llm-kept", "llm-hides"];

/// The regions of the loader only a module that has a database has.
const DB_REGIONS: [&str; 6] = ["db-text", "db", "db-own", "db-hooks", "db-flag", "db-ready"];

/// Those a module that has a database or uses files has: where the database is, which is
/// opened by the one and kept from the other (decision 0132).
const KEPT_REGIONS: [&str; 6] = [
    "kept-options",
    "kept-given",
    "kept-flag",
    "kept-give",
    "kept-trace",
    "kept-trace-open",
];

/// The regions of the loader only a module that uses files has.
const FILES_REGIONS: [&str; 12] = [
    "files-help",
    "files-first",
    "files-both",
    "files",
    "files-own",
    "files-options",
    "files-ready",
    "files-hooks",
    "files-given",
    "files-flag",
    "files-module",
    "files-give",
];

/// Functions the loader hands a module that few programs call: the region that holds each,
/// and the imports that ask for it.
const ASKED_FOR: [(&str, &[&str]); 15] = [
    ("asked-finite", &["json_finite"]),
    ("asked-parse", &["parse_ok"]),
    ("asked-assert", &["assert_fail"]),
    ("asked-assert-names", &["assert_fail"]),
    ("asked-buffers", &["track", "untrack", "kept"]),
    ("asked-registry", &["track", "untrack", "kept"]),
    (
        "asked-utf8",
        &["utf8_length", "utf8_count", "utf8_write", "utf8_read"],
    ),
    (
        "asked-utf8-kept",
        &["utf8_length", "utf8_count", "utf8_write", "utf8_read"],
    ),
    ("asked-runes", &["str_split_next"]),
    ("asked-rune", &["str_rune_next"]),
    ("asked-format", &["format_double", "format_long"]),
    ("asked-format-of", &["format_double", "format_long"]),
    (
        "asked-text",
        &[
            "str_contains",
            "str_starts_with",
            "str_index_of",
            "str_upper",
            "str_lower",
            "str_trim",
            "str_trim_start",
            "str_trim_end",
            "str_replace",
            "str_pad_left",
            "str_pad_right",
            "str_index_panic",
        ],
    ),
    ("asked-await", &["task_await"]),
    ("asked-hand", &["owner_hand"]),
];

/// The regions of the loader only a module that makes calls a trace holds has (decision 0133).
const CALLS_REGIONS: [&str; 8] = [
    "calls",
    "calls-options",
    "calls-hooks",
    "calls-end",
    "calls-task",
    "calls-file",
    "calls-give",
    "calls-line",
];

/// Those only a module that reads its `args` has.
const ARGS_REGIONS: [&str; 5] = [
    "args",
    "args-options",
    "args-hooks",
    "args-flag",
    "args-give",
];

/// Those only a module that reads what is piped into it has.
const STDIN_REGIONS: [&str; 3] = ["stdin", "stdin-ready", "stdin-hooks"];

/// The regions of the `http` region that only a module with `Std.Http` has, and what stands
/// in the place of each (decision 0007).
const HTTP_REGIONS: [(&str, &str); 7] = [
    ("http-told", ""),
    ("http-line", ""),
    ("http-crumb", ""),
    ("http-policy", ""),
    // `cairn:llm` writes its own header, and passes no `auth`.
    (
        "http-auth",
        "const authFor = (_, auth) => { if (auth.length > 0) throw httpFail(\"Refused\", \"no `auth` here\"); return null; };",
    ),
    ("http-send", ""),
    ("http-program", "const OWN_HTTP = null;"),
];

/// The regions no program's loader has: how a test's model answers from a recording
/// (decision 0115), and how a test gets a database (decision 0113) and files (decision 0132)
/// of its own.
/// What holds a package to the hosts, the settings, the models and the folders that its line in
/// `cairn.toml` names (decision 0146): each beside what it holds, and most programs have none.
const LIMITS_REGIONS: [&str; 8] = [
    "limits",
    "limits-bind",
    "limits-net",
    "limits-http",
    "limits-llm",
    "limits-files",
    "limits-place",
    "limits-where",
];

const TEST_REGIONS: [&str; 22] = [
    "db-seen",
    "evals",
    "evals-options",
    "evals-hooks",
    "llm-test",
    "llm-kit",
    "llm-asks",
    "llm-asks-hook",
    "llm-asks-clock",
    "http-tape",
    "http-tape-own",
    "http-tape-allows",
    "http-tape-send",
    "http-tape-hook",
    "http-tape-idle",
    "http-tape-made",
    "db-test",
    "db-memory",
    "db-tables",
    "files-test",
    "files-tests",
    "files-late",
];

/// Whether the module imports a function of the loader's whose name starts with `prefix`.
fn imports_with_prefix(wasm: &[u8], prefix: &str) -> bool {
    wasmparser::Parser::new(0).parse_all(wasm).any(|p| match p {
        Ok(wasmparser::Payload::ImportSection(reader)) => reader
            .into_imports()
            .flatten()
            .any(|i| i.module == "cairn" && i.name.starts_with(prefix)),
        _ => false,
    })
}

/// Whether the module imports one of the loader's functions named here.
fn imports_any(wasm: &[u8], names: &[&str]) -> bool {
    wasmparser::Parser::new(0).parse_all(wasm).any(|p| match p {
        Ok(wasmparser::Payload::ImportSection(reader)) => reader
            .into_imports()
            .flatten()
            .any(|i| i.module == "cairn" && names.contains(&i.name)),
        _ => false,
    })
}

/// Whether the module exports one of the functions named here.
fn exports_any(wasm: &[u8], names: &[&str]) -> bool {
    wasmparser::Parser::new(0).parse_all(wasm).any(|p| match p {
        Ok(wasmparser::Payload::ExportSection(reader)) => reader
            .into_iter()
            .flatten()
            .any(|e| names.contains(&e.name)),
        _ => false,
    })
}

/// `src` with the lines from `// @region name` to `// @end name` replaced by `stub`.
fn without_region(src: &str, name: &str, stub: &str) -> String {
    let begin = format!("// @region {name}");
    let end = format!("// @end {name}");
    let mut out = String::with_capacity(src.len());
    let mut inside = false;
    // A marker is its own line, indented or not, followed by nothing or by `: why`: so
    // `host` never matches `host-wait`.
    let begins = |line: &str| {
        let t = line.trim_start();
        t == begin
            || t.strip_prefix(&begin)
                .is_some_and(|rest| rest.starts_with(':'))
    };
    for line in src.lines() {
        if begins(line) {
            inside = true;
            out.push_str(stub);
            out.push('\n');
        } else if inside {
            inside = line.trim_start() != end;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The loader as it ships: its first line (what wrote it), and none of its other comment
/// lines, its blank lines or its indentation, which are more than a quarter of it and count
/// against the size budgets (decisions 0007 and 0120). Whole lines only: a comment after code
/// stays, and so does each line, so a place in an error is still one to look at. That is safe
/// because no string or template literal in the loader spans lines, which
/// `the_loader_has_no_string_that_spans_lines` holds it to.
///
/// What is between `// @text NAME` and `// @end-text` is JavaScript for another process: it
/// ships as `const NAME = "...";`, stripped in the same way.
fn as_shipped(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut in_block = false;
    let mut text: Option<(&str, String)> = None;
    for (i, line) in src.lines().enumerate() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix("// @text ") {
            text = Some((name, std::mem::take(&mut out)));
            continue;
        }
        if t == "// @end-text" {
            if let Some((name, before)) = text.take() {
                let own = std::mem::replace(&mut out, before);
                out.push_str(&format!(
                    "const {name} = {};\n",
                    crate::diag::json_str(&own)
                ));
            }
            continue;
        }
        if in_block {
            in_block = !t.ends_with("*/");
            continue;
        }
        if i > 0 && (t.is_empty() || t.starts_with("//")) {
            continue;
        }
        if t.starts_with("/*") {
            in_block = !t.ends_with("*/");
            continue;
        }
        out.push_str(t);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod loader_tests {
    use super::*;

    /// A module gets a loader without the parts it can't reach: the logs without a
    /// `cairn.logs` section, the clock and the generator without a `host_` import.
    /// A built program refuses a grant that names no capability (decision 0143), so its loader
    /// has to know them all.
    #[test]
    fn the_loader_knows_every_capability() {
        let list: Vec<String> = crate::check::ty::CAPABILITIES
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect();
        let line = format!("const CAPABILITIES = [{}];", list.join(", "));
        assert!(LOADER.contains(&line), "{line}");
    }

    #[test]
    fn a_module_gets_a_loader_without_what_it_cannot_reach() {
        let full = loader_js("p.wasm");
        let bare = b"\0asm\x01\0\0\0".to_vec();
        let mut logs = bare.clone();
        logs.extend(super::super::logs_section(&["{\"types\":{}}".to_string()]));
        // A module that imports the named functions of the loader's, and exports the first of
        // them under each of the names in `offers`.
        let importing_and = |names: &[&str], offers: &[&str]| {
            use wasm_encoder::{
                EntityType, ExportKind, ExportSection, ImportSection, Module, TypeSection, ValType,
            };
            let mut types = TypeSection::new();
            types.ty().function([], [ValType::I64]);
            let mut imports = ImportSection::new();
            for name in names {
                imports.import("cairn", name, EntityType::Function(0));
            }
            let mut m = Module::new();
            m.section(&types);
            m.section(&imports);
            if !offers.is_empty() {
                let mut exports = ExportSection::new();
                for name in offers {
                    exports.export(name, ExportKind::Func, 0);
                }
                m.section(&exports);
            }
            m.finish()
        };
        let importing = |names: &[&str]| importing_and(names, &[]);
        let host = importing(&["host_now_nanos"]);
        let mut both = host.clone();
        both.extend(super::super::logs_section(&["{\"types\":{}}".to_string()]));
        let has = |js: &str, what: &str| js.contains(what);
        let slim = loader_js_for("p.wasm", &bare);
        assert!(!has(&slim, "log_record") && !has(&slim, "host_now_nanos"));
        assert!(
            has(&slim, "const makeLogs = () => ({});"),
            "the logs' stub is missing"
        );
        assert!(
            has(&slim, "const makeHost = () =>"),
            "the host's stub is missing"
        );
        assert!(
            full.len() > slim.len() + 8000,
            "{} against {}",
            full.len(),
            slim.len()
        );
        // The checks values cross by go with a module's bindings and its logs, and with
        // nothing else: a hello world carries none of them.
        assert!(has(&slim, "const bindExterns = () =>") && !has(&slim, "function fromShape"));
        let logging = loader_js_for("p.wasm", &logs);
        assert!(has(&logging, "log_record") && !has(&logging, "host_now_nanos"));
        assert!(has(&logging, "function toShape"));
        let timing = loader_js_for("p.wasm", &host);
        assert!(!has(&timing, "log_record") && has(&timing, "host_now_nanos"));
        assert!(!has(&timing, "function fromShape"));
        let binding = {
            let mut m = bare.clone();
            m.extend(super::super::externs_section(&[
                "{\"types\":{}}".to_string()
            ]));
            loader_js_for("p.wasm", &m)
        };
        assert!(has(&binding, "function fromShape") && !has(&binding, "log_record"));
        // What makes a program's `public` functions JavaScript's to call goes with a program
        // that has one.
        let offering = {
            let mut m = bare.clone();
            m.extend(super::super::lines_of(super::super::EXPORTS, &[
                "{\"name\":\"F\",\"export\":\"cairn.x.0\",\"params\":[],\"names\":[],\"ret\":\"void\"}"
                    .to_string(),
                "{\"types\":{}}".to_string(),
            ]));
            loader_js_for("p.wasm", &m)
        };
        for part in ["function offeredFunctions", "defineProperty(out, OFFERED"] {
            assert!(has(&offering, part) && !has(&binding, part), "{part}");
        }
        assert!(
            has(&timing, "host_sleep"),
            "the host-wait region went with the host's"
        );
        assert!(!has(&loader_js_for("p.wasm", &both), "function jsonParse"));
        // JSON goes with the checks values cross by, and a module with every part gets
        // the whole loader.
        let json = loader_js_for("p.wasm", &importing(&["json_read"]));
        assert!(has(&json, "function jsonParse") && has(&json, "function fresh"));
        assert!(!has(&json, "log_record") && !has(&slim, "function jsonParse"));
        let mut all = importing(&["host_now_nanos", "json_read"]);
        all.extend(super::super::logs_section(&["{\"types\":{}}".to_string()]));
        assert!(!has(
            &loader_js_for("p.wasm", &all),
            "async function httpSend"
        ));
        // The loader's own request function goes with a binding of `cairn:http`, and its
        // server with one of `cairn:serve`, which writes a record for each request and so
        // brings the logs. A module with both gets the whole loader.
        let send = "{\"name\":\"Send\",\"module\":\"cairn:http\",\"js\":\"send\",\"params\":[],\"ret\":\"void\"}";
        let next = "{\"name\":\"Next\",\"module\":\"cairn:serve\",\"js\":\"next\",\"params\":[],\"ret\":\"void\"}";
        let with = |base: &[u8], externs: &[&str]| {
            let mut m = base.to_vec();
            let mut list: Vec<String> = externs.iter().map(|e| e.to_string()).collect();
            list.push("{\"types\":{}}".to_string());
            m.extend(super::super::externs_section(&list));
            loader_js_for("p.wasm", &m)
        };
        let requesting = with(&all, &[send]);
        assert!(has(&requesting, "async function httpSend"));
        assert!(!has(&requesting, "function makeServer"));
        let serving = with(&bare, &[next]);
        assert!(has(&serving, "function makeServer") && has(&serving, "log_record"));
        assert!(!has(&serving, "async function httpSend"));
        // What both read is with either: a name nobody declared stopped the first program
        // that asked a model, which sends requests and serves none.
        for part in [&requesting, &serving] {
            assert!(has(part, "const IN_WORKERD ="));
        }
        // `Std.Crypto`'s module goes with a binding of `cairn:crypto` and nothing else.
        let digest = "{\"name\":\"Digest\",\"module\":\"cairn:crypto\",\"js\":\"digest\",\"params\":[],\"ret\":\"void\"}";
        assert!(!has(&requesting, "cryptoDigest"));
        assert!(has(&with(&bare, &[digest]), "cryptoDigest"));
        // Its keys only with one that a program imports (decision 0150).
        let key = "{\"name\":\"Key\",\"module\":\"cairn:crypto\",\"js\":\"key\",\"params\":[],\"ret\":\"void\"}";
        assert!(!has(&with(&bare, &[digest]), "KEY_USES"));
        assert!(has(&with(&bare, &[key]), "KEY_USES"));
        let find = "{\"name\":\"Find\",\"module\":\"cairn:dom\",\"js\":\"find\",\"params\":[],\"ret\":\"void\"}";
        assert!(!has(&requesting, "DOM_SCHEMES") && has(&with(&bare, &[find]), "DOM_SCHEMES"));
        // `Std.Env`'s with a binding of `cairn:env` (decision 0100).
        let get = "{\"name\":\"Get\",\"module\":\"cairn:env\",\"js\":\"get\",\"params\":[],\"ret\":\"void\"}";
        // What the host named as secret is taken out of answers whether the program asks for it
        // or not (Phase 5's security audit, 5-4).
        assert!(has(&requesting, "settingOf") && has(&with(&bare, &[get]), "settingOf"));
        assert!(!has(&serving, "settingOf"));
        // `Std.Ai`'s goes with a binding of `cairn:llm`, and takes the requests with it; a
        // module that asks nothing has no line of it, nor of what it needs elsewhere.
        let ask = "{\"name\":\"Ask\",\"module\":\"cairn:llm\",\"js\":\"ask\",\"params\":[],\"ret\":\"void\"}";
        let asking = with(&bare, &[ask]);
        assert!(
            has(&asking, "OWN_MODULES[\"cairn:llm\"]") && has(&asking, "async function httpGet")
        );
        assert!(has(&asking, "--model") && has(&asking, "llmUnready("));
        // Of the requests, what only `Std.Http` reaches stays out, and comes with it.
        for part in ["httpStream", "httpSend", "netPolicy", "httpCall"] {
            assert!(!has(&asking, part), "{part}");
        }
        assert!(has(&asking, "const OWN_HTTP = null;") && has(&asking, "no `auth` here"));
        let sending = with(&bare, &[ask, send]);
        for part in ["httpStream", "httpSend(", "netPolicy", "httpCall"] {
            assert!(has(&sending, part) && has(&requesting, part), "{part}");
        }
        assert!(!has(&sending, "no `auth` here") && !has(&requesting, "no `auth` here"));
        let silent = with(&all, &[send, next, digest, find, get]);
        for part in [
            "llmLimits",
            "llmHides",
            "llmUnready",
            "https://api.anthropic.com",
        ] {
            assert!(has(&asking, part) && !has(&silent, part), "{part}");
        }
        // But whatever can read an answer or a setting knows what the models' keys are called,
        // to take them out of it, though it asks no model (Phase 6's security audit, 6-1).
        let reading = with(&bare, &[get]);
        for part in ["llmFlags", "--model", "keysKept(", "hides: hiddenKeys("] {
            for (what, m) in [
                ("requests", &requesting),
                ("settings", &reading),
                ("a model", &asking),
                ("everything else", &silent),
            ] {
                assert!(has(m, part), "{part} with {what}");
            }
            assert!(!has(&serving, part) && !has(&slim, part), "{part}");
        }
        // An agent's part of it goes with a binding of `step` (decision 0125).
        let step = "{\"name\":\"Step\",\"module\":\"cairn:llm\",\"js\":\"step\",\"params\":[],\"ret\":\"void\"}";
        let agent = with(&bare, &[ask, step]);
        for part in ["LLM_STEPS", "LLM_TURNS", "cache_control", "tool_result"] {
            assert!(has(&agent, part) && !has(&asking, part), "{part}");
        }
        // So does what reads an answer as it is written, and what says what a request used.
        let pieces = "{\"name\":\"Pieces\",\"module\":\"cairn:llm\",\"js\":\"pieces\",\"params\":[],\"ret\":\"int\"}";
        let used = "{\"name\":\"Used\",\"module\":\"cairn:llm\",\"js\":\"used\",\"params\":[],\"ret\":\"void\"}";
        for (own, parts) in [
            (pieces, &["llmStreamed", "llmLetOut", "events: async"][..]),
            (used, &["llmCounted"]),
        ] {
            let other = if own == used { pieces } else { used };
            for part in parts {
                assert!(has(&with(&bare, &[ask, own]), part), "{part}");
                assert!(!has(&with(&bare, &[ask, other]), part), "{part}");
                assert!(!has(&agent, part), "{part}");
            }
        }
        // `Std.Db`'s goes with a binding of `cairn:db`.
        let open = "{\"name\":\"Open\",\"module\":\"cairn:db\",\"js\":\"open\",\"params\":[],\"ret\":\"void\"}";
        let keeping = with(&bare, &[open]);
        for part in [
            "OWN_DB",
            "dbConnect",
            "dbGiven(",
            "--database",
            "node:sqlite",
        ] {
            assert!(has(&keeping, part) && !has(&silent, part), "{part}");
            assert!(!has(&asking, part), "{part}");
        }
        // `Std.Mcp`'s goes with a binding of `cairn:mcp`.
        let read = "{\"name\":\"Read\",\"module\":\"cairn:mcp\",\"js\":\"read\",\"params\":[],\"ret\":\"void\"}";
        let offering = with(&bare, &[read]);
        for part in [
            "mcpRead",
            "mcpGave",
            "OWN_MODULES[\"cairn:mcp\"]",
            "await mcpAlone()",
        ] {
            assert!(has(&offering, part) && !has(&silent, part), "{part}");
            assert!(!has(&agent, part), "{part}");
        }
        // A stream from JavaScript, and a function lent to it, each go with a binding that has
        // one (decision 0085).
        let ticks = "{\"name\":\"Ticks\",\"module\":\"./a.mjs\",\"js\":\"ticks\",\"params\":[],\"ret\":\"void\",\"stream\":\"open\"}";
        let each = "{\"name\":\"Each\",\"module\":\"./a.mjs\",\"js\":\"each\",\"params\":[{\"fn\":\"0\",\"params\":[],\"ret\":\"void\"}],\"ret\":\"void\"}";
        let (flowing, lending) = (with(&bare, &[ticks]), with(&bare, &[each]));
        for part in ["const closeIt =", "x.stream === \"next\""] {
            assert!(
                has(&flowing, part) && !has(&lending, part) && !has(&asking, part),
                "{part}"
            );
        }
        for part in ["const lend =", "hooks.lent(d.fn)"] {
            assert!(has(&lending, part) && !has(&asking, part), "{part}");
        }
        // Files, `args` and the input each go with a binding of their own module's (decision
        // 0132).
        let bind = |module: &str, js: &str| {
            format!("{{\"name\":\"X\",\"module\":\"cairn:{module}\",\"js\":\"{js}\",\"params\":[],\"ret\":\"void\"}}")
        };
        let (text, args, line) = (
            bind("files", "text"),
            bind("args", "args"),
            bind("stdin", "line"),
        );
        for (own, parts) in [
            (
                &text,
                &["OWN_FILES", "filesReady(", "--program", "`Fs.${half}`"][..],
            ),
            (
                &args,
                &[
                    "OWN_MODULES[\"cairn:args\"]",
                    "options.args",
                    "is no option",
                ],
            ),
            (&line, &["makeStdin(", "STDIN_MOST", "options.input"]),
        ] {
            for part in parts {
                assert!(has(&with(&bare, &[own.as_str()]), part), "{part}");
                for other in [&text, &args, &line].iter().filter(|o| **o != own) {
                    assert!(!has(&with(&bare, &[other.as_str()]), part), "{part}");
                }
                assert!(!has(&asking, part) && !has(&silent, part), "{part}");
            }
        }
        // Task groups and streams go with a module that asks for one of either.
        for (import, part, other) in [
            ("group_next", "cairn.group_cancel =", "stream_next"),
            ("stream_next", "cairn.stream_yield =", "group_next"),
        ] {
            assert!(has(&loader_js_for("p.wasm", &importing(&[import])), part));
            assert!(!has(&loader_js_for("p.wasm", &importing(&[other])), part));
            assert!(!has(&asking, part), "{part}");
        }
        // What a host looks at a buffer with goes with a module that has one to show.
        for name in ["cairn.buffer_ptr", "cairn.bytes_new"] {
            let showing = loader_js_for("p.wasm", &importing_and(&["track"], &[name]));
            for part in ["export function view(", "export function newBytes("] {
                assert!(has(&showing, part) && !has(&asking, part), "{name}: {part}");
            }
        }
        // A function few programs call is there for one that does, and for no other.
        for (region, names) in super::ASKED_FOR {
            let whole = whole_loader();
            let from = whole.find(&format!("// @region {region}:")).unwrap();
            let to = whole.find(&format!("// @end {region}\n")).unwrap();
            let part = as_shipped(&whole[from..to]);
            // Without the line that names it, which is never shipped.
            let part = part.split_once('\n').unwrap().1.trim();
            assert!(!part.is_empty() && has(&full, part), "{region}");
            assert!(!has(&asking, part), "{region}");
            for name in names {
                assert!(
                    has(&loader_js_for("p.wasm", &importing(&[name])), part),
                    "{region}: {name}"
                );
            }
        }
        // What holds a package to its line goes with a binding of its own (decision 0146).
        let held = "{\"name\":\"Send#1\",\"module\":\"cairn:http\",\"js\":\"send\",\"params\":[],\"ret\":\"void\",\"limit\":1}";
        for part in ["const HOLDS =", "HOLDS[from]", "policy.held", "own[HELD]"] {
            assert!(has(&with(&bare, &[send, held]), part), "{part}");
            assert!(!has(&requesting, part), "{part}");
        }
        for part in ["HOLDS", "HELD", "heldBack", "limitOf"] {
            assert!(!has(&with(&bare, &[ask, step, open, get]), part), "{part}");
        }
        // A program that uses every part has the whole loader, but for what is a test's.
        let asked = super::ASKED_FOR.map(|(_, names)| names[0]);
        let calls = ["host_now_nanos", "json_read", "group_next", "stream_next"];
        let mut all = importing_and(&[&calls[..], &asked].concat(), &["cairn.buffer_ptr"]);
        all.extend(super::super::logs_section(&["{\"types\":{}}".to_string()]));
        let every = with(
            &all,
            &[
                send, next, digest, key, find, get, ask, step, pieces, used, open, read, ticks,
                each, &text, &args, &line, held,
            ],
        );
        for part in ["llmKit", "options.asks", "hooks.asks", "[Replay("] {
            assert!(!has(&every, part), "{part}");
        }
        assert!(has(&full, "llmKit") && has(&full, "options.asks?.busy()"));
        // Nor has any what applies migrations: a program never has a migration's rights.
        for part in [
            "dbInMemory",
            "dbApply",
            "dbMigrationGuard",
            "own(\"memory\")",
        ] {
            assert!(has(&full, part) && !has(&every, part), "{part}");
        }
        assert!(!has(&full, "dbCopy") && !has(&full, "const migrate ="));
        // Nor what answers a request from a recording: a program's requests are sent.
        for part in ["httpTaped", "tapeOf", "policy.tape", "options.asks?.tape"] {
            assert!(has(&full, part) && !has(&every, part), "{part}");
        }
        assert!(
            full.len() - every.len() < 13_000,
            "{}",
            full.len() - every.len()
        );
        // The markers are where `without_region` looks for them, each once.
        for name in [
            "logs",
            "host",
            "host-wait",
            "secrets",
            "bindings",
            "bind-lent",
            "bind-offers",
            "bind-offered",
            "groups",
            "views",
            "streams",
            "json",
            "http",
            "workerd",
            "serve",
            "crypto",
            "crypto-keys",
            "dom",
            "env",
            "mcp",
            "mcp-open",
            "mcp-alone",
            "mcp-given",
        ]
        .iter()
        .chain(&FILES_REGIONS)
        .chain(&LIMITS_REGIONS)
        .chain(&ARGS_REGIONS)
        .chain(&STDIN_REGIONS)
        .chain(&LLM_REGIONS)
        .chain(&AGENT_REGIONS)
        .chain(&PIECES_REGIONS)
        .chain(&USED_REGIONS)
        .chain(&STREAM_REGIONS)
        .chain(&DB_REGIONS)
        .chain(&KEPT_REGIONS)
        .chain(&TEST_REGIONS)
        .chain(&CALLS_REGIONS)
        .chain(HTTP_REGIONS.iter().map(|(name, _)| name))
        .chain(ASKED_FOR.iter().map(|(name, _)| name))
        {
            let begin = format!("// @region {name}:");
            let end = format!("// @end {name}\n");
            assert_eq!(whole_loader().matches(&begin).count(), 1, "{name}");
            assert_eq!(whole_loader().matches(&end).count(), 1, "{name}");
        }
    }

    /// Joined, the two files are one module: a name both declare would stop every program.
    #[test]
    fn no_name_is_declared_by_both_files() {
        let declared = |src: &str| -> std::collections::BTreeSet<String> {
            src.lines()
                .filter_map(|l| {
                    let l = l.strip_prefix("export ").unwrap_or(l);
                    let l = l.strip_prefix("async ").unwrap_or(l);
                    ["const ", "let ", "var ", "function ", "class "]
                        .iter()
                        .find_map(|w| l.strip_prefix(w))
                })
                .map(|l| {
                    l.trim_start_matches('*')
                        .trim_start()
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
                        .collect()
                })
                .collect()
        };
        let parts = [
            declared(LOADER),
            declared(LLM),
            declared(&joined(&without_region(DB, "db-alone", ""))),
            declared(&joined(&without_region(FILES, "files-alone", ""))),
            declared(MCP),
        ];
        // The database's other two are a module of their own.
        let engine = [declared(&joined(DB_SQLITE)), declared(&joined(DB_ENGINE))];
        assert!(parts[0].len() > 100 && parts[1].len() > 20 && parts[2].len() > 10);
        assert!(engine[0].len() > 20 && engine[1].len() > 2);
        for parts in [&parts[..], &engine[..]] {
            for (i, one) in parts.iter().enumerate() {
                for other in &parts[i + 1..] {
                    let both: Vec<&String> = one.intersection(other).collect();
                    assert!(both.is_empty(), "{both:?}");
                }
            }
        }
        // Read in whole, in its place, with none of its `export`s left.
        let whole = whole_loader();
        assert_eq!(whole.matches("OWN_LLM = {").count(), 1);
        assert_eq!(whole.matches("const OWN_DB = {").count(), 1);
        assert!(!whole.contains("@region db-alone") && !whole.contains("from \"./db-sqlite"));
        assert_eq!(
            whole.lines().filter(|l| l.starts_with("export ")).count(),
            LOADER.lines().filter(|l| l.starts_with("export ")).count()
        );
    }

    #[test]
    fn the_loader_has_no_string_that_spans_lines() {
        // A line with an odd number of backticks or quotes opens a string another line
        // closes, and stripping whole comment lines inside it would change its text.
        for (i, line) in whole_loader().lines().enumerate() {
            let code = line.split(" // ").next().unwrap_or(line);
            let ticks = code.matches('`').count() - code.matches("\\`").count();
            assert!(
                ticks % 2 == 0,
                "loader.mjs line {}: a template literal spans lines",
                i + 1
            );
        }
        // A block comment ends at the end of its line, so nothing after `*/` is dropped.
        let mut in_block = false;
        for (i, line) in whole_loader().lines().enumerate() {
            let t = line.trim();
            if t.starts_with("/*") || in_block {
                if let Some(at) = t.find("*/") {
                    assert_eq!(
                        at + 2,
                        t.len(),
                        "loader.mjs line {}: code after `*/`",
                        i + 1
                    );
                    in_block = false;
                } else {
                    in_block = true;
                }
            }
        }
    }

    #[test]
    fn the_shipped_loader_keeps_every_line_of_code() {
        let shipped = as_shipped(whole_loader());
        assert!(shipped.starts_with("// Loader written by `cairn build`"));
        let code = |s: &str| {
            s.lines()
                .filter(|l| {
                    let t = l.trim();
                    !(t.is_empty()
                        || t.starts_with("//")
                        || t.starts_with('*')
                        || t.starts_with("/*"))
                })
                .count()
        };
        // The text for another process is one line, which holds as many.
        let own = shipped
            .lines()
            .find_map(|l| l.strip_prefix("const DB_ENGINE = ")?.strip_suffix(';'))
            .expect("the engine's text");
        let own = crate::json::parse(own).expect("it is JSON");
        let own = own.as_str().unwrap();
        assert!(code(own) > 500 && !own.contains("\nimport ") && !own.contains("\nexport "));
        assert_eq!(code(&shipped) - 1 + code(own), code(whole_loader()));
        assert!(
            shipped.lines().all(|l| l == l.trim() && !l.is_empty()),
            "no line has space around it"
        );
        assert!(
            shipped.len() * 4 < whole_loader().len() * 3,
            "comments and indentation are more than a quarter of it"
        );
    }
}
