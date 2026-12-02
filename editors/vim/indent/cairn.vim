" Indentation for Cairn, following `cairn fmt`: a line inside brackets is one level in
" from the line that opened them (however many that line opened), and a line that
" carries a statement on is one level in from where the statement began.
if exists('b:did_indent')
  finish
endif
let b:did_indent = 1

setlocal nocindent nosmartindent autoindent
setlocal indentexpr=GetCairnIndent(v:lnum)
setlocal indentkeys=0{,0},0),0],!^F,o,O

let b:undo_indent = 'setlocal cindent< smartindent< autoindent< indentexpr< indentkeys<'

if exists('*GetCairnIndent')
  finish
endif

" What the character at a place is highlighted as.
function! s:Group(lnum, col) abort
  return synIDattr(synID(a:lnum, a:col, 1), 'name')
endfunction

" Whether a place is text rather than code: in a string or a comment.
function! s:IsText(lnum, col) abort
  return s:Group(a:lnum, a:col) =~# 'cairn\%(String\|RawString\|Escape\|BraceEscape\|Comment\|DocComment\|Todo\)'
endfunction

" The innermost bracket still open at the start of a place, as [line, column], or [0, 0].
function! s:Opener(lnum, col) abort
  let l:view = winsaveview()
  call cursor(a:lnum, a:col)
  let l:found = searchpairpos('[[({]', '', '[])}]', 'bnW', 's:IsText(line("."), col("."))')
  call winrestview(l:view)
  return l:found
endfunction

" The last character of the code on a line (before a comment and trailing space), or ''.
function! s:LastCode(lnum) abort
  let l:text = getline(a:lnum)
  let l:col = len(l:text)
  while l:col > 0
    let l:group = s:Group(a:lnum, l:col)
    if l:text[l:col - 1] !~# '\s' && l:group !~# 'cairn\%(Comment\|DocComment\|Todo\)'
      return l:text[l:col - 1]
    endif
    let l:col -= 1
  endwhile
  return ''
endfunction

" Whether a line ends a statement, or opens or continues a list of them.
function! s:Finished(lnum) abort
  let l:last = s:LastCode(a:lnum)
  if l:last ==# '' || l:last =~# '[;{},]'
    return 1
  endif
  " `[Tool]` on a line of its own is an attribute, not the start of something.
  return l:last ==# ']' && getline(a:lnum) =~# '^\s*\['
endfunction

" The previous line with code on it, not above `limit`; 0 if there is none.
function! s:PreviousCode(lnum, limit) abort
  let l:lnum = a:lnum - 1
  while l:lnum >= a:limit && l:lnum >= 1
    let l:first = match(getline(l:lnum), '\S') + 1
    " Not blank, not only a comment, and not wholly inside a string: the line a raw
    " string ends on counts, since code follows its closing quotes.
    if l:first > 0 && s:LastCode(l:lnum) !=# ''
          \ && !(s:Group(l:lnum, l:first) =~# 'cairnRawString' && s:Group(l:lnum, len(getline(l:lnum))) =~# 'cairnRawString')
      return l:lnum
    endif
    let l:lnum -= 1
  endwhile
  return 0
endfunction

" The indentation a bracket gives its contents to count from: usually its line's. A line
" that first closes a bracket from an earlier line (the `)` of a parameter list, then `{`)
" counts from where that earlier bracket did; and a `uses` or `where` line ends a
" declaration's heading, so the body counts from the declaration.
function! s:Home(opener) abort
  let [l:lnum, l:col] = a:opener
  " The bracket open when this line began. If the opener isn't inside it, the line
  " closed it first.
  let l:earlier = s:Opener(l:lnum, 1)
  if l:earlier[0] > 0
    let l:around = s:Opener(l:lnum, l:col)
    while l:around[0] > 0 && l:around != l:earlier && (l:around[0] > l:earlier[0] || (l:around[0] == l:earlier[0] && l:around[1] > l:earlier[1]))
      let l:around = s:Opener(l:around[0], l:around[1])
    endwhile
    if l:around != l:earlier
      return s:Home(l:earlier)
    endif
  endif
  if getline(l:lnum) =~# '^\s*\%(uses\|where\)\>' && indent(l:lnum) >= shiftwidth()
    return indent(l:lnum) - shiftwidth()
  endif
  return indent(l:lnum)
endfunction

function! GetCairnIndent(lnum) abort
  let l:text = getline(a:lnum)
  " Inside a string that runs over lines, or a block comment: the text is the author's.
  if a:lnum > 1 && s:Group(a:lnum, 1) =~# 'cairnRawString' && l:text !~# '^\s*\$\?"""'
    return -1
  endif
  if s:Group(a:lnum, 1) ==# 'cairnComment' && l:text !~# '^\s*/[/*]'
    return -1
  endif
  let l:first = match(l:text, '\S') + 1
  let l:opener = s:Opener(a:lnum, l:first > 0 ? l:first : 1)
  let l:open = l:opener[0] > 0
  if l:text =~# '^\s*[\])}]'
    return l:open ? s:Home(l:opener) : 0
  endif
  let l:base = l:open ? s:Home(l:opener) + shiftwidth() : 0
  if l:text =~# '^\s*{'
    return l:base
  endif
  " Walk back to where the statement this line belongs to began.
  let l:limit = l:open ? l:opener[0] + 1 : 1
  let l:start = -1
  let l:prev = s:PreviousCode(a:lnum, l:limit)
  while l:prev > 0 && !s:Finished(l:prev)
    let l:first_prev = match(getline(l:prev), '\S') + 1
    if s:Opener(l:prev, l:first_prev) != l:opener
      break
    endif
    let l:start = indent(l:prev)
    let l:prev = s:PreviousCode(l:prev, l:limit)
  endwhile
  return l:start >= 0 ? l:start + shiftwidth() : l:base
endfunction
