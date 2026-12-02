" Settings for Cairn files: comments, and the four-space indent `cairn fmt` uses.
if exists('b:did_ftplugin')
  finish
endif
let b:did_ftplugin = 1

setlocal comments=:///,://,s1:/*,mb:*,ex:*/
setlocal commentstring=//\ %s
setlocal formatoptions-=t formatoptions+=croql
setlocal expandtab shiftwidth=4 softtabstop=4 tabstop=4
setlocal suffixesadd=.crn
setlocal matchpairs+=<:>

" `gq` on the whole file, or :CairnFormat, runs the formatter.
if executable('cairn')
  command! -buffer CairnFormat silent write | silent execute '!cairn fmt ' . shellescape(expand('%')) | edit!
endif

let b:undo_ftplugin = 'setlocal comments< commentstring< formatoptions< expandtab< shiftwidth< softtabstop< tabstop< suffixesadd< matchpairs< | silent! delcommand -buffer CairnFormat'
