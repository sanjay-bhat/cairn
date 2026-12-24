//! The table's rows: every way one piece of Cairn runs another, and the types it may be on.

/// A type the code is added to, and where it is declared.
pub struct Of {
    pub what: &'static str,
    /// Its name, and an expression that gives one.
    pub ty: &'static str,
    pub value: &'static str,
    /// How a declaration of a method is written for it: in its own body or in an `extend`.
    pub own: bool,
    /// Whether it can be given an interface.
    pub named: bool,
}

pub const TYPES: &[Of] = &[
    Of {
        what: "a type of the entry file",
        ty: "Own",
        value: "Own(1)",
        own: true,
        named: true,
    },
    Of {
        what: "a type of the entry file, extended",
        ty: "Own",
        value: "Own(1)",
        own: false,
        named: true,
    },
    Of {
        what: "a type of another file, extended",
        ty: "Money",
        value: "Money(1)",
        own: false,
        named: true,
    },
    Of {
        what: "a type of the standard library, extended",
        ty: "ServerEvent",
        value: "ServerEvent(\"x\")",
        own: false,
        named: true,
    },
    Of {
        what: "a type of the language, extended",
        ty: "int",
        value: "3",
        own: false,
        named: false,
    },
    Of {
        what: "a list type, extended",
        ty: "List<string>",
        value: "[\"a\"]",
        own: false,
        named: false,
    },
];

/// One way of running a member. `T` is the type, `V` a value of it and `S` what the caller
/// sent; the whole is an expression that gives a `string`.
pub struct Way {
    pub what: &'static str,
    /// The interfaces the type says it implements.
    pub implements: &'static str,
    pub member: &'static str,
    /// Declared beside it.
    pub beside: &'static str,
    pub used: &'static str,
    /// Needs a type with a name of its own.
    pub named: bool,
}

pub const fn way(what: &'static str, member: &'static str, used: &'static str) -> Way {
    Way {
        what,
        implements: "",
        member,
        beside: "",
        used,
        named: false,
    }
}

pub const fn through(
    what: &'static str,
    implements: &'static str,
    member: &'static str,
    beside: &'static str,
    used: &'static str,
) -> Way {
    Way {
        what,
        implements,
        member,
        beside,
        used,
        named: true,
    }
}

pub const SWAP: &str = "public string Swap(string s) => Bump(s);";
pub const STORE: &str = "interface Store { string Swap(string s); }";
pub const NAMED: &str = "interface Named { string Name => \"n\"; }";

pub fn ways() -> Vec<Way> {
    vec![
        way("a method", SWAP, "V.Swap(S)"),
        way("a method as a value", SWAP, "Run(V.Swap, S)"),
        way("a method in a `let`", SWAP, "{ let f = V.Swap; f(S) }"),
        way(
            "a method of an option's value",
            SWAP,
            "Some(V)?.Swap(S) ?? \"\"",
        ),
        way(
            "a method in a lambda",
            SWAP,
            "[S].Select(s => V.Swap(s)).Join(\"\")",
        ),
        way(
            "a generic method",
            "public string Swap<U>(string s, U u) => Bump(s);",
            "V.Swap(S, 1)",
        ),
        way(
            "a generic method given its types",
            "public string Swap<U>(string s) => Bump(s);",
            "V.Swap<int>(S)",
        ),
        way(
            "a static method",
            "public static string Swap(string s) => Bump(s);",
            "T.Swap(S)",
        ),
        way(
            "a static method as a value",
            "public static string Swap(string s) => Bump(s);",
            "Run(T.Swap, S)",
        ),
        way(
            "a generic static method",
            "public static string Swap<U>(string s) => Bump(s);",
            "T.Swap<int>(S)",
        ),
        way(
            "an async method",
            "public async string Swap(string s) => Bump(s);",
            "await V.Swap(S)",
        ),
        way(
            "a stream's method",
            "public async Stream<string> Swap(string s) { yield Bump(s); }",
            "{ var out = \"\"; await foreach (x in V.Swap(S)) { out = x; } out }",
        ),
        way(
            "a property",
            "public string Was => Bump(\"x\");",
            "V.Was",
        ),
        way(
            "a property of an option's value",
            "public string Was => Bump(\"x\");",
            "Some(V)?.Was ?? \"\"",
        ),
        way(
            "a method that another member calls by its bare name",
            "public string Swap(string s) => Bump(s); public string Two(string s) => Swap(s);",
            "V.Two(S)",
        ),
        way(
            "a method that another member calls on `this`",
            "public string Swap(string s) => Bump(s); public string Two(string s) => this.Swap(s);",
            "V.Two(S)",
        ),
        through(
            "a method through an interface",
            "Store",
            SWAP,
            STORE,
            "{ let st: Store = V; st.Swap(S) }",
        ),
        through(
            "a method through an interface it was passed as",
            "Store",
            SWAP,
            STORE,
            "Through(V, S)",
        ),
        through(
            "a method through a list of an interface",
            "Store",
            SWAP,
            STORE,
            "{ let all: List<Store> = [V]; all[0].Swap(S) }",
        ),
        through(
            "a method through a bound",
            "Store",
            SWAP,
            STORE,
            "Bound(V, S)",
        ),
        through(
            "a method as a value through a bound",
            "Store",
            SWAP,
            STORE,
            "BoundValue(V, S)",
        ),
        through(
            "a property through an interface",
            "Named",
            "public string Name => Bump(\"x\");",
            NAMED,
            "{ let n: Named = V; n.Name }",
        ),
        through(
            "a property through a bound",
            "Named",
            "public string Name => Bump(\"x\");",
            NAMED,
            "NameOf(V)",
        ),
        through(
            "an interface's default body",
            "Tag",
            "",
            "interface Tag { string Tagged(string s) => Bump(s); }",
            "V.Tagged(S)",
        ),
        through(
            "an interface's default body, through the interface",
            "Tag",
            "",
            "interface Tag { string Tagged(string s) => Bump(s); }",
            "{ let t: Tag = V; t.Tagged(S) }",
        ),
        through(
            "a method an interface's default body calls",
            "Tag",
            "public string Swap(string s) => Bump(s);",
            "interface Tag { string Swap(string s); string Tagged(string s) => Swap(s); }",
            "{ let t: Tag = V; t.Tagged(S) }",
        ),
        through(
            "`ToString` in a string",
            "",
            "public string ToString() => Bump(\"x\");",
            "",
            "$\"{V}\"",
        ),
        through(
            "`ToString` of what a list holds",
            "",
            "public string ToString() => Bump(\"x\");",
            "",
            "$\"{[V]}\"",
        ),
        through(
            "`ToString` of a type parameter's value",
            "",
            "public string ToString() => Bump(\"x\");",
            "",
            "Shown(V)",
        ),
        through(
            "`CompareTo` in a comparison",
            "Comparable<T>",
            "public int CompareTo(T other) => Bump(\"x\").Length;",
            "",
            "if (V < V) \"a\" else \"b\"",
        ),
        through(
            "`CompareTo` in a list's order",
            "Comparable<T>",
            "public int CompareTo(T other) => Bump(\"x\").Length;",
            "",
            "$\"{[V, V].Max() == None}\"",
        ),
        through(
            "`CompareTo` through a bound",
            "Comparable<T>",
            "public int CompareTo(T other) => Bump(\"x\").Length;",
            "",
            "Larger(V, V)",
        ),
        through(
            "`From` by a `?`",
            "From<string>",
            "public static T From(string s) { Bump(s); return V; }",
            "Result<int, string> Fails(string s) => Err(s); Result<int, T> Turned(string s) => Ok(Fails(s)?);",
            "{ let _ = Turned(S); \"\" }",
        ),
    ]
}

/// The ways that aren't a member of some type: what is declared, and what a handler gives.
pub const FREE: &[(&str, &str, &str)] = &[
    ("a function", "", "Bump(r.Url)"),
    (
        "a generic function",
        "string G<T>(T t) => Bump(\"x\");",
        "G(1)",
    ),
    ("a function in a `let`", "", "{ let f = Bump; f(r.Url) }"),
    (
        "a function given to another",
        "string Run(Func<string, string> f) => f(\"x\");",
        "Run(Bump)",
    ),
    (
        "a function given to the library",
        "",
        "[r.Url].Select(Bump).Join(\"\")",
    ),
    (
        "a lambda given to the library",
        "",
        "$\"{[r.Url].Where(s => Bump(s) == s)}\"",
    ),
    (
        "a function in a list",
        "",
        "{ let all = [Bump]; all[0](r.Url) }",
    ),
    (
        "a function in a record",
        "record Has(Func<string, string> F);",
        "Has(Bump).F(r.Url)",
    ),
    (
        "a function a function gives",
        "Func<string, string> Give() => Bump;",
        "Give()(r.Url)",
    ),
    (
        "a local function",
        "",
        "{ string L(string s) => Bump(s); L(r.Url) }",
    ),
    (
        "a lambda in a `let`",
        "",
        "{ let f = (string s) => Bump(s); f(r.Url) }",
    ),
    (
        "a constructor",
        "class C { public string S; public C(string s) { S = Bump(s); } }",
        "C(r.Url).S",
    ),
    (
        "a field's first value",
        "class C { public string S = Bump(\"x\"); }",
        "C().S",
    ),
    (
        "a record's default",
        "record D(int N, string S = Bump(\"x\"));",
        "D(1).S",
    ),
    (
        "a parameter's default",
        "string P(int n, string s = Bump(\"x\")) => s;",
        "P(1)",
    ),
    (
        "a match's arm",
        "",
        "match r.Url { \"a\" => \"b\", u => Bump(u) }",
    ),
    (
        "the right of a `??`",
        "string? No() => None;",
        "No() ?? Bump(r.Url)",
    ),
    (
        "a function that calls itself",
        "string Rec(int n) => if (n == 0) Bump(\"x\") else Rec(n - 1);",
        "Rec(2)",
    ),
    (
        "two functions that call each other",
        "string A(int n) => if (n == 0) Bump(\"x\") else B(n - 1);\nstring B(int n) => A(n);",
        "A(2)",
    ),
    (
        "a value a function is behind",
        "let kept = Bump;",
        "kept(r.Url)",
    ),
    (
        "a value a lambda is behind",
        "let kept = (string s) => Bump(s);",
        "kept(r.Url)",
    ),
];

/// What the ways use, in the entry file.
pub const HELPERS: &str = "\
string Run(Func<string, string> f, string s) => f(s);
string Shown<T>(T t) => $\"{t}\";
string Larger<T>(T a, T b) where T : Comparable<T> => if (a.CompareTo(b) > 0) \"a\" else \"b\";
";
pub const STORES: &str = "\
string Through(Store st, string s) => st.Swap(s);
string Bound<T>(T t, string s) where T : Store => t.Swap(s);
string BoundValue<T>(T t, string s) where T : Store => Run(t.Swap, s);
";
