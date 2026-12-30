" Syntax highlighting for Cairn (https://cairnlang.ing).
if exists('b:current_syntax')
  finish
endif

syntax case match

" Comments
syntax keyword cairnTodo contained TODO FIXME NOTE XXX
syntax match cairnDocComment "///.*$" contains=cairnTodo,@Spell
syntax match cairnComment "//\%(/\)\@!.*$" contains=cairnTodo,@Spell
syntax match cairnComment "////.*$" contains=cairnTodo,@Spell
syntax region cairnComment start="/\*" end="\*/" contains=cairnTodo,@Spell

" Words
syntax keyword cairnConditional if else match when
syntax keyword cairnRepeat while for foreach in
syntax keyword cairnStatement return break continue await yield
syntax keyword cairnKeyword is with uses using where
syntax keyword cairnStorage let var
syntax keyword cairnStructure record class enum interface extend
syntax keyword cairnModifier public private static async extern
" `opaque` is a word only before `record`, `enum` or `class`.
syntax match cairnModifier "\<opaque\>\ze\s\+\(record\|enum\|class\)\>"
syntax keyword cairnTest test eval
syntax keyword cairnBoolean true false
syntax keyword cairnConstant None
syntax keyword cairnSelf this
syntax keyword cairnType int long byte float double bool string void
syntax keyword cairnBuiltin Some Ok Err panic todo
syntax keyword cairnModule Console Math Assert
syntax keyword cairnReserved actor const dyn effect impl macro module new null protected

" Names: a capital starts a type, a function, a property or a case.
syntax match cairnTypeName "\<\u\w*\>"
syntax match cairnFunction "\<\h\w*\>\ze\s*\%(<[^<>()]*>\)\?\s*("
" `[Tool("x")]` opens a line or a parameter; `xs[Count]` is an index, not an attribute.
syntax match cairnAttribute "\%(^\s*\|[(,]\s*\)\[\s*\zs\u\w*\ze\s*[(\],]"

" Numbers
syntax match cairnNumber "\<\d[0-9_]*L\?\>"
syntax match cairnNumber "\<0x[0-9a-fA-F_]\+L\?\>"
syntax match cairnNumber "\<0b[01_]\+L\?\>"
syntax match cairnFloat "\<\d[0-9_]*\.\d[0-9_]*\%([eE][+-]\?\d\+\)\?f\?\>"
syntax match cairnFloat "\<\d[0-9_]*[eE][+-]\?\d\+f\?\>"
syntax match cairnFloat "\<\d[0-9_]*f\>"

" Strings. What's inside `{...}` of a `$"..."` is code.
syntax match cairnEscape contained "\\\%([nrt0\\\"'{}]\|u{\x\{1,6}}\)"
" A hole ends at its own brace: braces inside it (a lambda's body, a match) nest. What is
" named after `TOP` is left out, so the rule itself says what it may be in.
syntax region cairnHoleNested contained containedin=cairnHole,cairnHoleNested transparent start="{" end="}" contains=TOP,cairnComment,cairnDocComment
syntax region cairnHole contained matchgroup=cairnHoleBrace start="{" end="}" contains=TOP,cairnComment,cairnDocComment
" After the hole's rule, so that `{{` is two braces of text and not a hole opening.
syntax match cairnBraceEscape contained "{{\|}}"
syntax region cairnString start=+"+ skip=+\\"+ end=+"\|$+ contains=cairnEscape,@Spell
syntax region cairnString start=+\$"+ skip=+\\"+ end=+"\|$+ contains=cairnEscape,cairnBraceEscape,cairnHole
syntax region cairnRawString start=+"""+ end=+"""+ contains=@Spell
syntax region cairnRawString start=+\$"""+ end=+"""+ contains=cairnBraceEscape,cairnHole

" Operators
syntax match cairnOperator "=>\|\.\.=\?\|??\|?\.\|==\|!=\|<=\|>=\|&&\|||"

highlight default link cairnTodo Todo
highlight default link cairnDocComment SpecialComment
highlight default link cairnComment Comment
highlight default link cairnConditional Conditional
highlight default link cairnRepeat Repeat
highlight default link cairnStatement Statement
highlight default link cairnKeyword Keyword
highlight default link cairnStorage StorageClass
highlight default link cairnStructure Structure
highlight default link cairnModifier StorageClass
highlight default link cairnTest Structure
highlight default link cairnBoolean Boolean
highlight default link cairnConstant Constant
highlight default link cairnSelf Identifier
highlight default link cairnType Type
highlight default link cairnTypeName Type
highlight default link cairnBuiltin Function
highlight default link cairnModule Identifier
highlight default link cairnReserved Error
highlight default link cairnFunction Function
highlight default link cairnAttribute PreProc
highlight default link cairnNumber Number
highlight default link cairnFloat Float
highlight default link cairnEscape SpecialChar
highlight default link cairnBraceEscape SpecialChar
highlight default link cairnHoleBrace Delimiter
highlight default link cairnString String
highlight default link cairnRawString String
highlight default link cairnOperator Operator

" A raw string can run for many lines, and a quote inside it mustn't start a new string:
" work out the colours from the top of the file.
syntax sync fromstart

let b:current_syntax = 'cairn'
