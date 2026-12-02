;;; cairn-mode.el --- Major modes for the Cairn language  -*- lexical-binding: t; -*-

;; Author: The Cairn contributors
;; URL: https://github.com/sanjay-bhat/cairn
;; Version: 0.0.0
;; Package-Requires: ((emacs "29.1"))
;; Keywords: languages
;; SPDX-License-Identifier: MIT OR Apache-2.0

;;; Commentary:

;; Editing support for Cairn (https://cairnlang.ing), a language for building AI software.
;;
;; `cairn-mode' highlights with regular expressions and works everywhere.
;; `cairn-ts-mode' highlights with the tree-sitter grammar, when Emacs was built with
;; tree-sitter and the grammar is installed (see editors/README.md).  Files ending in
;; .crn open in `cairn-ts-mode' when it can work and `cairn-mode' otherwise.
;;
;; Both set up Eglot for `cairn lsp', the language server: M-x eglot gives errors with
;; quick fixes, hover, go to definition, rename, completion and formatting.

;;; Code:

(require 'treesit nil t)

(defgroup cairn nil
  "Support for the Cairn language."
  :group 'languages
  :link '(url-link "https://cairnlang.ing"))

(defcustom cairn-indent-offset 4
  "How many spaces one level of indentation is: `cairn fmt' uses four."
  :type 'integer
  :safe #'integerp)

(defcustom cairn-server-command '("cairn" "lsp")
  "The command that runs the Cairn language server."
  :type '(repeat string))

(defvar cairn-mode-syntax-table
  (let ((table (make-syntax-table)))
    ;; `//' to the end of the line, and `/* ... */'.
    (modify-syntax-entry ?/ ". 124b" table)
    (modify-syntax-entry ?* ". 23" table)
    (modify-syntax-entry ?\n "> b" table)
    (modify-syntax-entry ?\" "\"" table)
    (modify-syntax-entry ?\\ "\\" table)
    (modify-syntax-entry ?_ "_" table)
    (modify-syntax-entry ?$ "'" table)
    (dolist (c '(?+ ?- ?% ?& ?| ?< ?> ?= ?! ?? ?. ?:))
      (modify-syntax-entry c "." table))
    table)
  "Syntax table for Cairn.")

(defconst cairn--keywords
  '("if" "else" "match" "when" "while" "for" "foreach" "in" "return" "break" "continue"
    "await" "is" "with" "uses" "using" "where" "let" "var" "record" "class" "enum"
    "interface" "extend" "test" "eval" "public" "static" "async" "extern"))

(defconst cairn--primitive-types
  '("int" "long" "byte" "float" "double" "bool" "string" "void"))

(defconst cairn--reserved
  '("actor" "const" "dyn" "effect" "impl" "macro" "module" "new" "null" "private"
    "protected" "yield"))

(defconst cairn-font-lock-keywords
  `(("^[ \t]*\\(///.*\\)$" 1 'font-lock-doc-face t)
    (,(regexp-opt cairn--keywords 'symbols) . 'font-lock-keyword-face)
    (,(regexp-opt cairn--reserved 'symbols) . 'font-lock-warning-face)
    (,(regexp-opt '("true" "false" "None") 'symbols) . 'font-lock-constant-face)
    (,(regexp-opt '("this") 'symbols) . 'font-lock-builtin-face)
    (,(regexp-opt '("Some" "Ok" "Err" "panic" "Console" "Math" "Assert") 'symbols)
     . 'font-lock-builtin-face)
    (,(regexp-opt cairn--primitive-types 'symbols) . 'font-lock-type-face)
    ;; `[Tool("lookup")]'
    ("\\[[ \t]*\\([A-Z][A-Za-z0-9_]*\\)[ \t]*[](,]" 1 'font-lock-preprocessor-face)
    ;; A name before `(' is a function being declared or called.
    ("\\_<\\([A-Za-z_][A-Za-z0-9_]*\\)\\_>[ \t]*\\(?:<[^<>()\n]*>\\)?[ \t]*("
     1 'font-lock-function-name-face)
    ("\\_<\\(?:let\\|var\\)[ \t]+\\([a-z_][A-Za-z0-9_]*\\)" 1 'font-lock-variable-name-face)
    ;; Types, properties and cases start with a capital.
    ("\\_<[A-Z][A-Za-z0-9_]*\\_>" . 'font-lock-type-face)
    ("\\_<\\(?:0x[0-9a-fA-F_]+L?\\|0b[01_]+L?\\|[0-9][0-9_]*\\(?:\\.[0-9][0-9_]*\\)?\\(?:[eE][+-]?[0-9]+\\)?[Lf]?\\)\\_>"
     . 'font-lock-number-face))
  "Highlighting for `cairn-mode'.")

(defun cairn--syntax-propertize (start end)
  "Mark the quotes of raw strings between START and END, so `\"\"\"' is one string."
  (goto-char start)
  (funcall
   (syntax-propertize-rules
    ;; The three quotes that open or close a raw string: the first and last carry the
    ;; string, the ones between are plain.
    ("\\(\"\\)\"\\(\"\\)"
     (1 (unless (nth 4 (save-excursion (syntax-ppss (match-beginning 0)))) (string-to-syntax "|")))
     (2 (unless (nth 4 (save-excursion (syntax-ppss (match-beginning 0)))) (string-to-syntax "|")))))
   start end))

(defun cairn-indent-line ()
  "Indent the current line: one level for each bracket still open before it."
  (interactive)
  (let* ((indent
          (save-excursion
            (back-to-indentation)
            (let ((state (syntax-ppss)))
              (cond
               ;; Inside a string or a block comment: leave the line alone.
               ((nth 3 state) nil)
               ((nth 4 state) nil)
               (t
                (let ((depth (car state)))
                  ;; A line that starts by closing a bracket goes back with it.
                  (when (looking-at "[]})]") (setq depth (1- depth)))
                  (* cairn-indent-offset (max depth 0))))))))
         (offset (- (current-column) (current-indentation))))
    (when indent
      (indent-line-to indent)
      (when (> offset 0) (forward-char offset)))))

;;;###autoload
(define-derived-mode cairn-mode prog-mode "Cairn"
  "Major mode for the Cairn language."
  :syntax-table cairn-mode-syntax-table
  (setq-local comment-start "// ")
  (setq-local comment-end "")
  (setq-local comment-start-skip "///?[ \t]*")
  (setq-local comment-multi-line t)
  (setq-local indent-tabs-mode nil)
  (setq-local tab-width cairn-indent-offset)
  (setq-local indent-line-function #'cairn-indent-line)
  (setq-local electric-indent-chars (append "{}()[]" electric-indent-chars))
  (setq-local syntax-propertize-function #'cairn--syntax-propertize)
  (setq-local font-lock-defaults '(cairn-font-lock-keywords)))

(defvar cairn-ts--font-lock-settings nil
  "Highlighting for `cairn-ts-mode', made the first time the mode starts.")

(defun cairn-ts--font-lock-settings ()
  "The tree-sitter highlighting rules, following the grammar's own highlights.scm."
  (or cairn-ts--font-lock-settings
      (setq cairn-ts--font-lock-settings
            (treesit-font-lock-rules
             :language 'cairn
             :feature 'comment
             '((doc_comment) @font-lock-doc-face
               (comment) @font-lock-comment-face)
             :language 'cairn
             :feature 'string
             '((text) @font-lock-string-face
               (escape) @font-lock-escape-face
               (brace_escape) @font-lock-escape-face
               (format) @font-lock-constant-face)
             :language 'cairn
             :feature 'keyword
             '(["if" "else" "match" "when" "while" "for" "foreach" "in" "return" "await" "let"
                "var" "record" "class" "enum" "interface" "extend" "test" "eval" "using"
                "uses" "where" "with" "is"]
               @font-lock-keyword-face
               (break_expression) @font-lock-keyword-face
               (continue_expression) @font-lock-keyword-face
               (modifiers ["public" "static" "async" "extern"] @font-lock-keyword-face))
             :language 'cairn
             :feature 'constant
             '((number) @font-lock-number-face
               (boolean) @font-lock-constant-face
               ((identifier) @font-lock-constant-face (:match "\\`None\\'" @font-lock-constant-face)))
             :language 'cairn
             :feature 'type
             '((named_type name: (identifier) @font-lock-type-face)
               (record_declaration name: (identifier) @font-lock-type-face)
               (class_declaration name: (identifier) @font-lock-type-face)
               (enum_declaration name: (identifier) @font-lock-type-face)
               (interface_declaration name: (identifier) @font-lock-type-face)
               (type_parameters (identifier) @font-lock-type-face)
               (enum_case name: (identifier) @font-lock-constant-face)
               (case_pattern name: (identifier) @font-lock-constant-face))
             :language 'cairn
             :feature 'definition
             '((function_declaration name: (identifier) @font-lock-function-name-face)
               (parameter name: (identifier) @font-lock-variable-name-face)
               (let_statement pattern: (identifier) @font-lock-variable-name-face)
               (field_declaration name: (identifier) @font-lock-property-name-face)
               (property_declaration name: (identifier) @font-lock-property-name-face)
               (attribute_item name: (identifier) @font-lock-preprocessor-face))
             :language 'cairn
             :feature 'function
             '((call_expression function: (identifier) @font-lock-function-call-face)
               (call_expression
                function: (field_expression field: (identifier) @font-lock-function-call-face)))
             :language 'cairn
             :feature 'property
             '((field_expression field: (identifier) @font-lock-property-use-face))))))

(defun cairn-ts--ready-p ()
  "Whether `cairn-ts-mode' can work here: tree-sitter, and the Cairn grammar."
  (and (fboundp 'treesit-ready-p) (treesit-ready-p 'cairn t)))

;;;###autoload
(define-derived-mode cairn-ts-mode cairn-mode "Cairn"
  "Major mode for the Cairn language, highlighted with tree-sitter."
  (when (cairn-ts--ready-p)
    (treesit-parser-create 'cairn)
    (setq-local font-lock-defaults nil)
    (setq-local treesit-font-lock-settings (cairn-ts--font-lock-settings))
    (setq-local treesit-font-lock-feature-list
                '((comment definition) (keyword string type) (constant function) (property)))
    (setq-local treesit-simple-imenu-settings
                '(("Function" "\\`function_declaration\\'" nil nil)
                  ("Type" "\\`\\(?:record\\|class\\|enum\\|interface\\)_declaration\\'" nil nil)))
    (treesit-major-mode-setup)))

;;;###autoload
(defun cairn-mode-for-file ()
  "Open a Cairn file in `cairn-ts-mode' when it can work, `cairn-mode' otherwise."
  (if (cairn-ts--ready-p) (cairn-ts-mode) (cairn-mode)))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.crn\\'" . cairn-mode-for-file))

(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs
               `((cairn-mode cairn-ts-mode) . ,cairn-server-command)))

(provide 'cairn-mode)
;;; cairn-mode.el ends here
