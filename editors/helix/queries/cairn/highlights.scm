; Highlighting for Cairn, with Helix's names for the colours.
; Written by editors/build.mjs from tree-sitter-cairn/queries/highlights.scm: change that file, not this one.

; --------------------------------------------------------------------------- comments
(doc_comment) @comment.line.documentation
(comment) @comment

; ----------------------------------------------------------------------------- values
(number) @constant.numeric
(boolean) @constant.builtin.boolean
(unit) @constant.builtin
; A string's quotes and its text; what's inside `{...}` is code and keeps its own colours.
(string ["\"" "$\"" "\"\"\"" "$\"\"\""] @string)
(text) @string
(single_quoted) @string
(escape) @constant.character.escape
(brace_escape) @constant.character.escape
(format) @string.special.symbol

; ------------------------------------------------------------------------------ names
(identifier) @variable
(this) @variable.builtin

; Types and things named like them. Cairn's convention: types, functions, properties and
; cases start with a capital, locals and parameters don't.
((identifier) @type
  (#match? @type "^[A-Z]"))
(named_type name: (identifier) @type)
(named_type name: (qualified_name (identifier) @type))
(type_parameters (identifier) @type)
(where_clause (identifier) @type)
((named_type name: (identifier) @type.builtin)
  (#match? @type.builtin "^(int|long|byte|float|double|bool|string|void)$"))

(record_declaration name: (identifier) @type)
(class_declaration name: (identifier) @type)
(enum_declaration name: (identifier) @type)
(interface_declaration name: (identifier) @type)
(enum_case name: (identifier) @constructor)
(case_pattern name: (identifier) @constructor)
; In `Shape.Circle(r)` the last name is the case; what comes before it is the type.
(case_pattern name: (qualified_name (identifier) @constructor .))

(parameter name: (identifier) @variable.parameter)
(lambda_expression parameters: (identifier) @variable.parameter)
(argument name: (identifier) @variable.parameter)

(field_expression field: (identifier) @variable.other.member)
(field_declaration name: (identifier) @variable.other.member)
(property_declaration name: (identifier) @variable.other.member)
(with_field name: (identifier) @variable.other.member)

(function_declaration name: (identifier) @function)
(constructor_declaration name: (identifier) @constructor)
(call_expression function: (identifier) @function)
(call_expression function: (generic_name name: (identifier) @function))
(call_expression function: (field_expression field: (identifier) @function.method))
(call_expression
  function: (generic_name name: (field_expression field: (identifier) @function.method)))

(attribute_item name: (identifier) @attribute)
(uses_clause (identifier) @attribute)
(uses_directive (identifier) @attribute)
(capability_declaration "capability" @keyword)
(capability_declaration name: (qualified_name (identifier) @attribute))
(capability_declaration parent: (identifier) @attribute)

; What the language and its library provide.
((identifier) @constant.builtin
  (#match? @constant.builtin "^(None)$"))
((identifier) @function.builtin
  (#match? @function.builtin "^(Some|Ok|Err|panic|todo)$"))
((identifier) @namespace
  (#match? @namespace "^(Console|Math|Assert)$"))
(wildcard) @variable.builtin

; --------------------------------------------------------------------------- keywords
[
  "if" "else" "match" "when" "while" "for" "foreach" "in" "return" "await" "yield"
] @keyword
(break_expression) @keyword
(continue_expression) @keyword

[
  "let" "var" "record" "class" "enum" "interface" "extend" "test" "eval" "using" "uses"
  "where" "with" "is"
] @keyword

(modifiers ["public" "private" "static" "async" "extern" "opaque"] @keyword.storage.modifier)

; -------------------------------------------------------------------------- operators
[
  "=>" ".." "..=" "??" "?." "?" "==" "!=" "<=" ">=" "<" ">" "=" "+=" "-=" "*=" "/=" "%="
  "&&" "||" "!" "+" "-" "*" "/" "%" "++" "--"
] @operator

["(" ")" "[" "]" "{" "}"] @punctuation.bracket
["," ";" ":" "."] @punctuation.delimiter
(type_arguments ["<" ">"] @punctuation.bracket)
(type_parameters ["<" ">"] @punctuation.bracket)

; The braces of a hole in a string, after the rule for brackets: a later rule wins.
(interpolation
  "{" @punctuation.special
  "}" @punctuation.special)
