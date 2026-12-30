" Tests Cairn's Vim files in a real Vim, with no window:
"   vim -es -u NONE -i NONE -N -n --cmd 'set rtp^=editors/vim' -S editors/test/vim.test.vim
" It opens a small program and asks Vim what each word is highlighted as. What it found
" goes to the file named by $CAIRN_TEST_OUT (or the screen): a Vim with no terminal can't
" be relied on to have one to write to.
set nomore
filetype plugin indent on
syntax on
let s:lines = [
      \ '/// Twice the number.',
      \ 'public int Double(int n) => n * 2; // doubles',
      \ 'record Cell(int Row) { }',
      \ 'foreach (c in cells) { Console.Print($"{c.Row:F2} ok\n"); }',
      \ 'let none: int? = None;',
      \ 'let x = 0x1F + 2.5f + 42L;',
      \ 'let raw = """',
      \ '    not "closed" here',
      \ '    """;',
      \ 'let after = new Thing();',
      \ ]
let s:file = tempname() . '.crn'
call writefile(s:lines, s:file)
execute 'edit ' . fnameescape(s:file)
let s:failures = []

function! s:Group(line, needle, ...) abort
  let l:col = stridx(getline(a:line), a:needle) + 1 + (a:0 ? a:1 : 0)
  return synIDattr(synID(a:line, l:col, 1), 'name')
endfunction
function! s:Is(line, needle, want, ...) abort
  let l:got = call('s:Group', [a:line, a:needle] + a:000)
  if l:got !=# a:want
    call add(s:failures, printf('line %d `%s`: wanted %s, got %s', a:line, a:needle, a:want, l:got))
  endif
endfunction

if &filetype !=# 'cairn'
  call add(s:failures, 'a .crn file has filetype ' . &filetype)
endif
if &shiftwidth != 4 || !&expandtab || &commentstring !=# '// %s'
  call add(s:failures, 'the settings for Cairn files were not applied')
endif
call s:Is(1, 'Twice', 'cairnDocComment')
call s:Is(2, 'public', 'cairnModifier')
call s:Is(2, 'int', 'cairnType')
call s:Is(2, 'Double', 'cairnFunction')
call s:Is(2, '=>', 'cairnOperator')
call s:Is(2, '2;', 'cairnNumber')
call s:Is(2, 'doubles', 'cairnComment')
call s:Is(3, 'record', 'cairnStructure')
call s:Is(3, 'Cell', 'cairnFunction')
call s:Is(4, 'foreach', 'cairnRepeat')
call s:Is(4, 'in ', 'cairnRepeat')
call s:Is(4, 'Console', 'cairnModule')
call s:Is(4, 'Print', 'cairnFunction')
call s:Is(4, 'Row', 'cairnTypeName')
call s:Is(4, ' ok', 'cairnString', 1)
call s:Is(4, '\n', 'cairnEscape')
call s:Is(5, 'let', 'cairnStorage')
call s:Is(5, 'None', 'cairnConstant')
call s:Is(6, '0x1F', 'cairnNumber')
call s:Is(6, '2.5f', 'cairnFloat')
call s:Is(6, '42L', 'cairnNumber')
call s:Is(8, 'closed', 'cairnRawString')
" After a raw string with quotes in it, code is code again.
call s:Is(10, 'let', 'cairnStorage')
call s:Is(10, 'new', 'cairnReserved')

" What the first review found: an index isn't an attribute, and a hole ends at its own brace.
call delete(s:file)
let s:more = [
      \ 'let a = ys[Count];',
      \ '[Tool, Replay("x")]',
      \ 'let s = $"{xs.Select(x => { x })} tail";',
      \ 'let t = $"{{braces}} {v}";',
      \ '//// not documentation',
      \ 'let u = $"{v with { Name = "new" }}";',
      \ ]
call writefile(s:more, s:file)
execute 'edit! ' . fnameescape(s:file)
call s:Is(1, 'Count', 'cairnTypeName')
call s:Is(2, 'Tool', 'cairnAttribute')
call s:Is(3, 'tail', 'cairnString')
call s:Is(3, ';', '')
call s:Is(4, '{{', 'cairnBraceEscape')
call s:Is(4, 'braces', 'cairnString')
call s:Is(5, 'not', 'cairnComment')
" The braces of a `with` nest in a hole: the first of the two that end it is the `with`'s.
call s:Is(6, 'new', 'cairnString')
call s:Is(6, '}}', 'cairnHole')
call s:Is(6, '}}', 'cairnHoleBrace', 1)
call delete(s:file)

" Indenting a program `cairn fmt` has formatted changes nothing, in any of them.
let s:changed = []
for s:f in readfile($CAIRN_TEST_PROGRAMS)
  execute 'edit! ' . fnameescape(s:f)
  let s:before = getline(1, '$')
  silent normal! gg=G
  let s:after = getline(1, '$')
  if s:before != s:after
    for s:i in range(len(s:before))
      if s:before[s:i] !=# get(s:after, s:i, '')
        call add(s:changed, fnamemodify(s:f, ':t') . ':' . (s:i + 1) . ' is indented differently: ' . get(s:after, s:i, ''))
        break
      endif
    endfor
  endif
  silent edit!
endfor
call extend(s:failures, s:changed[:9])

let s:out = empty($CAIRN_TEST_OUT) ? '/dev/stdout' : $CAIRN_TEST_OUT
if empty(s:failures)
  call writefile(['vim: the syntax file works in Vim ' . v:version . '.'], s:out)
  qall!
else
  call writefile(['vim: FAILED'] + s:failures, s:out)
  cquit!
endif
