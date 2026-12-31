/**
 * The tree-sitter grammar for Cairn (decision 0012): a real parser that editors use for
 * highlighting, folding and selection. It follows `crates/cairn-compiler/src/syntax/parser.rs`,
 * which is the language's own parser and has the last word.
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

// As in parser.rs: loosest first. A range sits between comparison and `+`; `with` binds
// tighter than a unary minus; `await f()?` is `(await f())?`.
const PREC = {
  lambda: 1,
  assign: 2,
  coalesce: 4,
  or: 5,
  and: 6,
  equal: 7,
  compare: 8,
  is: 8,
  range: 9,
  add: 10,
  mul: 11,
  unary: 12,
  with: 13,
  try: 14,
  await: 15,
  postfix: 16,
};

// Words that can't be names (lexer.rs `Kw::ALL`).
const KEYWORDS = [
  "async", "await", "break", "class", "continue", "else", "enum", "eval", "extend", "extern",
  "false", "for", "foreach", "if", "in", "interface", "is", "let", "match", "private", "public",
  "record",
  "return", "static", "test", "this", "true", "uses", "using", "var", "when", "where", "while",
  "with", "yield",
];

const commaSep = (rule) => optional(commaSep1(rule));
const commaSep1 = (rule) => seq(rule, repeat(seq(",", rule)), optional(","));

export default grammar({
  name: "cairn",

  extras: ($) => [/\s/, $.doc_comment, $.comment],

  word: ($) => $.identifier,

  // A keyword is never an identifier, wherever it's written.
  reserved: {
    global: (_) => KEYWORDS,
  },

  supertypes: ($) => [$._expression, $._type, $._pattern, $._declaration],

  conflicts: ($) => [
    // `opaque (` starts a call of a variable, or a declaration that returns a tuple.
    [$.modifiers, $._expression],
    [$._expression, $._branch],
    [$.case_pattern],
    [$.qualified_name, $._pattern],
    // `Name<...>` may open a generic type, a generic call, or a comparison.
    [$._expression, $.generic_name],
    [$.named_type, $.generic_name],
    [$._expression, $.named_type, $.generic_name],
    // `(a, b)` may be a tuple, a tuple type, a pattern, or a lambda's parameters.
    [$._expression, $.parameter],
    [$.qualified_name, $._expression],
    [$.unit, $.lambda_parameters],
    [$.unit, $.tuple_type],
    [$.attribute_item, $._expression],
    [$.foreach_expression],
    [$.enum_case],
    [$.qualified_name],
    [$.enum_case, $.named_type],
    [$.enum_case, $.constructor_declaration],
    [$.uses_clause],
    [$._pattern, $.case_pattern],
    [$.parameter, $.named_type, $._expression],
    [$._block_like, $._expression],
    [$._expression, $.lambda_expression],
  ],

  rules: {
    source_file: ($) =>
      repeat(choice($.using_directive, $.uses_directive, $.capability_declaration, $._declaration, $._statement)),

    using_directive: ($) => seq("using", choice($.identifier, $.qualified_name), ";"),
    // A capability may have a dot: `Db.Read` (chapter 3).
    uses_directive: ($) => seq("uses", commaSep1(choice($.identifier, $.qualified_name)), ";"),

    // `capability Tracker.Search : Tool;`: a capability the project declares, a narrower one
    // of the language's (decision 0093), which a package offers others with `public` (decision
    // 0146). `capability` is a word only here.
    capability_declaration: ($) =>
      seq(optional("public"), "capability", field("name", $.qualified_name), ":", field("parent", choice($.identifier, $.qualified_name)), ";"),

    // ------------------------------------------------------------------ declarations

    _declaration: ($) =>
      choice(
        $.function_declaration,
        $.record_declaration,
        $.class_declaration,
        $.enum_declaration,
        $.interface_declaration,
        $.extend_declaration,
        $.test_declaration,
        $.eval_declaration,
      ),

    // `[Tool]`, `[Range(1, 5)]`, `[Replay("x"), Allow(Net)]`
    attribute: ($) => seq("[", commaSep1($.attribute_item), "]"),
    attribute_item: ($) => seq(field("name", choice($.identifier, $.qualified_name)), optional($.arguments)),
    // `opaque` is a word only here, before `record`, `enum` or `class` (decision 0040).
    modifiers: ($) => repeat1(choice("public", "private", "static", "async", "extern", "opaque")),

    function_declaration: ($) =>
      seq(
        repeat($.attribute),
        optional($.modifiers),
        field("return_type", $._type),
        field("name", $.identifier),
        optional($.type_parameters),
        field("parameters", $.parameters),
        optional($.uses_clause),
        repeat($.where_clause),
        choice(seq("=>", field("body", $._expression), ";"), field("body", $.block), ";"),
      ),

    type_parameters: ($) => seq("<", commaSep1($.identifier), ">"),
    parameters: ($) => seq("(", commaSep($.parameter), ")"),
    parameter: ($) =>
      seq(
        repeat($.attribute),
        optional(field("type", $._type)),
        field("name", $.identifier),
        optional(seq("=", field("default", $._expression))),
      ),
    uses_clause: ($) => seq("uses", commaSep1(choice($.identifier, $.qualified_name))),
    where_clause: ($) => seq("where", $.identifier, ":", commaSep1($._type)),
    implements: ($) => seq(":", commaSep1($._type)),

    record_declaration: ($) =>
      seq(
        repeat($.attribute),
        optional($.modifiers),
        "record",
        field("name", $.identifier),
        optional($.type_parameters),
        field("parameters", $.parameters),
        optional($.implements),
        choice(";", field("body", $.members)),
      ),
    class_declaration: ($) =>
      seq(
        repeat($.attribute),
        optional($.modifiers),
        "class",
        field("name", $.identifier),
        optional($.type_parameters),
        optional($.implements),
        field("body", $.members),
      ),
    enum_declaration: ($) =>
      seq(
        repeat($.attribute),
        optional($.modifiers),
        "enum",
        field("name", $.identifier),
        optional($.type_parameters),
        optional($.implements),
        field("body", $.enum_body),
      ),
    enum_body: ($) => seq("{", commaSep($.enum_case), repeat($._member), "}"),
    enum_case: ($) => seq(repeat($.attribute), field("name", $.identifier), optional(field("parameters", $.parameters))),
    interface_declaration: ($) =>
      seq(
        repeat($.attribute),
        optional($.modifiers),
        "interface",
        field("name", $.identifier),
        optional($.type_parameters),
        field("body", $.members),
      ),
    extend_declaration: ($) => seq("extend", field("type", $._type), optional($.implements), field("body", $.members)),
    test_declaration: ($) => seq(repeat($.attribute), "test", field("name", $.string), field("body", $.block)),
    eval_declaration: ($) =>
      seq(repeat($.attribute), "eval", field("name", $.string), "foreach", "(", $._pattern, "in", $._expression, ")", field("body", $.block)),

    members: ($) => seq("{", repeat($._member), "}"),
    _member: ($) => choice($.function_declaration, $.field_declaration, $.property_declaration, $.constructor_declaration),
    field_declaration: ($) =>
      seq(
        repeat($.attribute),
        optional($.modifiers),
        field("type", $._type),
        field("name", $.identifier),
        optional(seq("=", field("value", $._expression))),
        ";",
      ),
    property_declaration: ($) =>
      seq(
        repeat($.attribute),
        optional($.modifiers),
        field("type", $._type),
        field("name", $.identifier),
        "=>",
        field("body", $._expression),
        ";",
      ),
    constructor_declaration: ($) =>
      seq(repeat($.attribute), optional($.modifiers), field("name", $.identifier), field("parameters", $.parameters), field("body", $.block)),

    // ------------------------------------------------------------------------ types

    _type: ($) => choice($.named_type, $.tuple_type, $.optional_type),
    named_type: ($) =>
      prec.right(seq(field("name", choice($.identifier, $.qualified_name)), optional($.type_arguments), optional($.uses_clause))),
    type_arguments: ($) => seq("<", commaSep1($._type), ">"),
    tuple_type: ($) => seq("(", commaSep($._type), ")"),
    optional_type: ($) => prec(PREC.postfix, seq($._type, token.immediate("?"))),
    qualified_name: ($) => seq($.identifier, repeat1(seq(".", $.identifier))),

    // ------------------------------------------------------------------- statements

    _statement: ($) => choice($.let_statement, $.using_statement, $.expression_statement),
    // `using (let b = Bytes(n)) { ... }`: the buffer is freed when the block ends.
    using_statement: ($) =>
      seq(
        "using",
        "(",
        choice("let", "var"),
        field("pattern", $._pattern),
        optional(seq(":", field("type", $._type))),
        "=",
        field("value", $._expression),
        ")",
        field("body", $.block),
      ),
    let_statement: ($) =>
      seq(
        // `public let Limit: int = 3;`: a constant at the top of a file, and who sees it.
        optional($.modifiers),
        optional("using"),
        choice("let", "var"),
        field("pattern", $._pattern),
        optional(seq(":", field("type", $._type))),
        optional(seq("=", field("value", $._expression))),
        // `let Some(user) = Find(id) else { return ...; };` (decision 0056).
        optional(seq("else", field("else", $.block))),
        ";",
      ),
    expression_statement: ($) =>
      // A statement that ends in a block ends there: what follows on the next line is a
      // new statement, not more of this one.
      choice(seq($._expression, ";"), prec.dynamic(5, $._block_like)),
    _block_like: ($) => choice($.if_expression, $.match_expression, $.while_expression, $.for_expression, $.foreach_expression, $.block),

    block: ($) => seq("{", repeat(choice($._statement, $._declaration)), optional(field("value", $._expression)), "}"),

    // ------------------------------------------------------------------ expressions

    _expression: ($) =>
      choice(
        $.identifier,
        // `opaque` is a word only before `record`, `enum` and `class`: anywhere a
        // declaration could start it is read as that word first, so a variable of
        // the name is let back in here.
        alias("opaque", $.identifier),
        // `capability` likewise: a word only before a capability's name.
        alias("capability", $.identifier),
        $.number,
        $.string,
        $.boolean,
        $.unit,
        $.this,
        $.parenthesized_expression,
        $.tuple_expression,
        $.list_expression,
        $.map_expression,
        $.field_expression,
        $.call_expression,
        $.generic_name,
        $.index_expression,
        $.unary_expression,
        $.binary_expression,
        $.assignment_expression,
        $.update_expression,
        $.try_expression,
        $.await_expression,
        $.range_expression,
        $.is_expression,
        $.with_expression,
        $.lambda_expression,
        $.return_expression,
        $.yield_expression,
        $.break_expression,
        $.continue_expression,
        $.if_expression,
        $.match_expression,
        $.while_expression,
        $.for_expression,
        $.foreach_expression,
        $.block,
      ),

    this: (_) => "this",
    boolean: (_) => choice("true", "false"),
    unit: (_) => seq("(", ")"),
    parenthesized_expression: ($) => seq("(", $._expression, ")"),
    tuple_expression: ($) => seq("(", $._expression, ",", commaSep($._expression), ")"),
    list_expression: ($) => seq("[", commaSep($._expression), "]"),
    map_expression: ($) => choice(seq("[", ":", "]"), seq("[", commaSep1($.map_entry), "]")),
    map_entry: ($) => seq(field("key", $._expression), ":", field("value", $._expression)),

    field_expression: ($) =>
      prec(PREC.postfix, seq(field("object", $._expression), choice(".", "?."), field("field", $.identifier))),
    // `Parse<int>`, `Llm.Ask<Review>`: explicit type arguments, before a call.
    generic_name: ($) => prec.dynamic(2, seq(field("name", choice($.identifier, $.field_expression)), $.type_arguments)),
    call_expression: ($) => prec(PREC.postfix, seq(field("function", $._expression), field("arguments", $.arguments))),
    arguments: ($) => seq("(", commaSep($.argument), ")"),
    argument: ($) => seq(optional(seq(field("name", $.identifier), ":")), field("value", $._expression)),
    index_expression: ($) => prec(PREC.postfix, seq(field("object", $._expression), "[", field("index", $._expression), "]")),
    try_expression: ($) => prec(PREC.try, seq($._expression, "?")),
    update_expression: ($) => prec(PREC.postfix, seq($._expression, choice("++", "--"))),
    await_expression: ($) => prec(PREC.await, seq("await", $._expression)),
    unary_expression: ($) => prec(PREC.unary, seq(field("operator", choice("-", "!")), field("operand", $._expression))),

    binary_expression: ($) => {
      const table = [
        [PREC.coalesce, "??", prec.right],
        [PREC.or, "||", prec.left],
        [PREC.and, "&&", prec.left],
        [PREC.equal, choice("==", "!="), prec.left],
        [PREC.compare, choice("<=", ">="), prec.left],
        [PREC.add, choice("+", "-"), prec.left],
        [PREC.mul, choice("*", "/", "%"), prec.left],
      ];
      // `<` and `>` lose to a reading as type arguments when both fit: `F<List<int>>(x)`
      // is one call, not two comparisons.
      const angle = prec.dynamic(
        -1,
        prec.left(PREC.compare, seq(field("left", $._expression), field("operator", choice("<", ">")), field("right", $._expression))),
      );
      return choice(
        angle,
        ...table.map(([level, operator, assoc]) =>
          // @ts-ignore
          assoc(level, seq(field("left", $._expression), field("operator", operator), field("right", $._expression))),
        ),
      );
    },
    range_expression: ($) =>
      prec.left(
        PREC.range,
        choice(
          seq(field("start", $._expression), choice("..", "..="), optional(field("end", $._expression))),
          seq(choice("..", "..="), optional(field("end", $._expression))),
        ),
      ),
    assignment_expression: ($) =>
      prec.right(
        PREC.assign,
        seq(field("left", $._expression), field("operator", choice("=", "+=", "-=", "*=", "/=", "%=")), field("right", $._expression)),
      ),
    is_expression: ($) => prec.left(PREC.is, seq(field("value", $._expression), "is", field("pattern", $._pattern))),
    with_expression: ($) => prec.left(PREC.with, seq($._expression, "with", "{", commaSep($.with_field), "}")),
    with_field: ($) => seq(field("name", $.identifier), "=", field("value", $._expression)),

    // `x => ...` is a lambda everywhere but in a guard, where `when ready => value` ends the
    // guard (parser.rs's `in_guard`). The grammar can't know which it is in, so a name before
    // `=>` is read both ways and the reading that fails is dropped.
    lambda_expression: ($) =>
      choice(
        prec.right(PREC.lambda, seq(field("parameters", $.lambda_parameters), "=>", field("body", $._expression))),
        prec.right(seq(field("parameters", $.identifier), "=>", field("body", $._expression))),
      ),
    lambda_parameters: ($) => seq("(", commaSep($.parameter), ")"),

    return_expression: ($) => prec.right(seq("return", optional($._expression))),
    // `yield item;`, in an `async Stream<T>` function (decision 0060).
    yield_expression: ($) => prec.right(seq("yield", $._expression)),
    break_expression: (_) => "break",
    continue_expression: (_) => "continue",

    if_expression: ($) =>
      prec.right(
        seq(
          "if",
          "(",
          field("condition", $._expression),
          ")",
          field("consequence", $._branch),
          optional(seq(choice("else", alias($._semicolon_else, "else")), field("alternative", $._branch))),
        ),
      ),
    // `if (c) F(); else G();`: the `;` ends the branch, and `else` still follows. One token,
    // so that a `;` with no `else` after it stays what ends the statement.
    _semicolon_else: (_) => token(prec(1, /;\s*else\s/)),
    // A branch that is a block ends at its brace: `if (a) { 1 } else { 2 } + 3` adds to
    // the whole `if`, not to the last block.
    _branch: ($) => choice(prec.dynamic(5, $.block), $._expression),
    // The comma after an arm may be left out after one that ends in a block.
    match_expression: ($) => seq("match", field("value", $._expression), "{", repeat(seq($.match_arm, optional(","))), "}"),
    match_arm: ($) =>
      seq(field("pattern", $._pattern), optional(seq("when", field("guard", $._expression))), "=>", field("value", $._expression)),
    while_expression: ($) => prec.right(seq("while", "(", field("condition", $._expression), ")", field("body", $._expression))),
    for_expression: ($) =>
      prec.right(
        seq(
          "for",
          "(",
          optional(choice($._for_let, $._expression)),
          ";",
          optional(field("condition", $._expression)),
          ";",
          optional(field("step", $._expression)),
          ")",
          field("body", $._expression),
        ),
      ),
    _for_let: ($) => seq(choice("let", "var"), $._pattern, optional(seq(":", $._type)), "=", $._expression),
    foreach_expression: ($) =>
      prec.right(
        seq(
          optional("await"),
          "foreach",
          "(",
          field("pattern", $._pattern),
          "in",
          field("value", $._expression),
          ")",
          field("body", $._expression),
        ),
      ),

    // --------------------------------------------------------------------- patterns

    _pattern: ($) =>
      choice($.wildcard, $.identifier, $.number, $.negative_number, $.string, $.boolean, $.case_pattern, $.tuple_pattern, $.list_pattern, $.parenthesized_pattern, $.unit),
    parenthesized_pattern: ($) => seq("(", $._pattern, ")"),
    wildcard: (_) => "_",
    negative_number: ($) => seq("-", $.number),
    // `Some(x)`, `Shape.Circle(r)`, `Shape.Empty`. With parentheses it is always a
    // pattern: `x is Some(v)` is not a call of `x is Some`.
    case_pattern: ($) =>
      choice(
        prec.dynamic(10, seq(field("name", choice($.identifier, $.qualified_name)), "(", commaSep($._pattern), ")")),
        field("name", $.qualified_name),
      ),
    tuple_pattern: ($) => seq("(", $._pattern, ",", commaSep($._pattern), ")"),
    // `[]`, `[first, ..]`, `[.., last]` (decision 0056): `..` binds nothing.
    list_pattern: ($) => seq("[", commaSep(choice($._pattern, $.rest_pattern)), "]"),
    rest_pattern: (_) => "..",

    // --------------------------------------------------------------------- literals

    number: (_) =>
      token(
        choice(
          /0[xX][0-9a-fA-F_]+L?/,
          /0[bB][01_]+L?/,
          /[0-9][0-9_]*\.[0-9][0-9_]*([eE][+-]?[0-9]+)?f?/,
          /[0-9][0-9_]*[eE][+-]?[0-9]+f?/,
          /[0-9][0-9_]*[Lf]?/,
        ),
      ),

    string: ($) =>
      choice(
        seq('"', repeat(choice($.escape, alias($._text, $.text))), '"'),
        seq('$"', repeat(choice($.escape, $.brace_escape, $.interpolation, alias($._text_in_holes, $.text))), '"'),
        seq('"""', repeat(alias($._raw_text, $.text)), '"""'),
        seq('$"""', repeat(choice($.brace_escape, $.interpolation, alias($._raw_text_in_holes, $.text))), '"""'),
        // Single quotes are error C0122 (decision 0042), read as the string they should be.
        alias(token(seq("'", repeat(choice(/[^'\\\n]/, /\\./)), "'")), $.single_quoted),
      ),
    _text: (_) => token.immediate(prec(1, /[^"\\\n]+/)),
    _text_in_holes: (_) => token.immediate(prec(1, /[^"\\{}\n]+/)),
    _raw_text: (_) => token.immediate(prec(1, /[^"]+|"[^"]|""[^"]/)),
    _raw_text_in_holes: (_) => token.immediate(prec(1, /[^"{}]+|"[^"{}]|""[^"{}]/)),
    escape: (_) => token.immediate(/\\([nrt0\\"'{}]|u\{[0-9a-fA-F]{1,6}\}|:[a-z0-9_+\-]+:)/),
    brace_escape: (_) => token.immediate(prec(2, choice("{{", "}}"))),
    interpolation: ($) => seq(token.immediate(prec(1, "{")), $._expression, optional($.format), "}"),
    format: (_) => token(seq(":", /[A-Za-z][A-Za-z0-9]*/)),

    identifier: (_) => /[\p{L}_][\p{L}\p{N}_]*/u,
    // Exactly three slashes: `////` is an ordinary comment (lexer.rs). Of two tokens the
    // same length, the one written first here wins, so this stays above `comment`.
    doc_comment: (_) => token(seq("///", optional(/[^/\n][^\n]*/))),
    comment: (_) => token(choice(seq("//", /[^\n]*/), seq("/*", /[^*]*\*+([^/*][^*]*\*+)*/, "/"))),
  },
});
