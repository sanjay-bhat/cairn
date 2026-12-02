;;; emacs.test.el --- Tests Cairn's Emacs modes in a real Emacs  -*- lexical-binding: t; -*-

;; Run by test/editors.test.mjs with `emacs --batch': the regular-expression mode, the
;; tree-sitter mode with the built grammar, and the language server through Eglot.

(require 'cl-lib)
(defvar cairn-test-failures nil)
(defun cairn-test-check (ok what)
  (unless ok (push what cairn-test-failures)))

(let* ((dir (getenv "CAIRN_TEST_DIR"))
       (cairn (getenv "CAIRN"))
       (file (expand-file-name "main.crn" dir)))
  (load (expand-file-name "../emacs/cairn-mode.el" (file-name-directory load-file-name)) nil t)
  (setq treesit-extra-load-path (list (getenv "CAIRN_TEST_GRAMMARS")))
  (setq cairn-server-command (list cairn "lsp"))
  (with-eval-after-load 'eglot
    (setq eglot-server-programs `(((cairn-mode cairn-ts-mode) . ,cairn-server-command))))

  (cl-flet ((face-at (needle &optional into)
              (save-excursion
                (goto-char (point-min))
                (search-forward needle)
                (let ((face (get-text-property (+ (match-beginning 0) (or into 0)) 'face)))
                  (if (listp face) (car face) face)))))

    ;; The mode that needs nothing but Emacs.
    (with-temp-buffer
      (insert-file-contents file)
      (cairn-mode)
      (font-lock-ensure)
      (cairn-test-check (eq (face-at "record") 'font-lock-keyword-face) "cairn-mode: `record' is a keyword")
      (cairn-test-check (eq (face-at "Cell") 'font-lock-function-name-face) "cairn-mode: `Cell(' is a function")
      (cairn-test-check (eq (face-at "/// Twice") 'font-lock-doc-face) "cairn-mode: a doc comment")
      (cairn-test-check (eq (face-at "int Double") 'font-lock-type-face) "cairn-mode: `int' is a type")
      (cairn-test-check (eq (face-at "null") 'font-lock-warning-face) "cairn-mode: `null' is marked")
      (cairn-test-check (eq (face-at "sum ") 'font-lock-string-face) "cairn-mode: a string")
      (cairn-test-check (eq (face-at "2;") 'font-lock-number-face) "cairn-mode: a number")
      ;; Indentation: inside the braces one level, the closing brace back out.
      (goto-char (point-min))
      (search-forward "return null;")
      (beginning-of-line)
      (delete-horizontal-space)
      (cairn-indent-line)
      (cairn-test-check (= (current-indentation) 4) "cairn-mode: a line inside braces is indented one level")
      (forward-line 1)
      (cairn-indent-line)
      (cairn-test-check (= (current-indentation) 0) "cairn-mode: a closing brace goes back"))

    ;; A raw string is one string, whatever is inside it: quotes, comment marks,
    ;; brackets, a backslash before its end.
    (with-temp-buffer
      (insert "let raw = \"\"\"\n    BODY with \"quotes\" // no comment /* nor this (((\n    \"\"\";\nlet after = 1;\nlet path = \"\"\"C:\\\"\"\";\nlet last = 2;\nlet xs = ys[Count];\n")
      (cairn-mode)
      (font-lock-ensure)
      (cairn-test-check (eq (face-at "BODY") 'font-lock-string-face) "cairn-mode: text inside a raw string")
      (cairn-test-check (eq (face-at "no comment") 'font-lock-string-face) "cairn-mode: `//' inside a raw string")
      (cairn-test-check (eq (face-at "let after") 'font-lock-keyword-face) "cairn-mode: code after a raw string")
      (cairn-test-check (eq (face-at "let last") 'font-lock-keyword-face) "cairn-mode: code after a raw string ending in a backslash")
      (cairn-test-check (eq (face-at "Count") 'font-lock-type-face) "cairn-mode: an index is not an attribute")
      ;; Brackets inside the string don't push later lines in, and its own lines stay put.
      (let ((before (buffer-string)))
        (indent-region (point-min) (point-max))
        (cairn-test-check (equal before (buffer-string)) "cairn-mode: indenting around a raw string changes nothing")))

    ;; Indenting a program `cairn fmt' has formatted changes nothing, in any of them.
    (let ((changed 0))
      (dolist (program (split-string (with-temp-buffer (insert-file-contents (getenv "CAIRN_TEST_PROGRAMS")) (buffer-string)) "\n" t))
        (with-temp-buffer
          (insert-file-contents program)
          (let ((before (buffer-string)) (inhibit-message t))
            (cairn-mode)
            (indent-region (point-min) (point-max))
            (unless (equal before (buffer-string))
              (setq changed (1+ changed))
              (when (<= changed 5)
                (cairn-test-check nil (format "cairn-mode: %s is indented differently from `cairn fmt'" (file-name-nondirectory program))))))))
      (ignore changed))

    ;; The tree-sitter mode, when this Emacs has tree-sitter.
    (if (not (and (fboundp 'treesit-available-p) (treesit-available-p)))
        (princ "emacs: (this Emacs has no tree-sitter: cairn-ts-mode wasn't tested)\n")
      (cairn-test-check (cairn-ts--ready-p) "cairn-ts-mode: the grammar wasn't found")
      (when (cairn-ts--ready-p)
        (with-temp-buffer
          (insert-file-contents file)
          (cairn-ts-mode)
          (font-lock-ensure)
          (cairn-test-check (not (treesit-node-check (treesit-buffer-root-node) 'has-error)) "cairn-ts-mode: the program parses")
          (cairn-test-check (eq (face-at "record") 'font-lock-keyword-face) "cairn-ts-mode: `record' is a keyword")
          (cairn-test-check (eq (face-at "Cell") 'font-lock-type-face) "cairn-ts-mode: a record's name is a type")
          (cairn-test-check (eq (face-at "Double(int") 'font-lock-function-name-face) "cairn-ts-mode: a function's name")
          (cairn-test-check (eq (face-at "/// Twice") 'font-lock-doc-face) "cairn-ts-mode: a doc comment")
          (cairn-test-check (eq (face-at "sum ") 'font-lock-string-face) "cairn-ts-mode: a string's text")
          (cairn-test-check (not (eq (face-at "total}") 'font-lock-string-face)) "cairn-ts-mode: code inside a string's braces")
          (cairn-test-check (eq (face-at "Print") 'font-lock-function-call-face) "cairn-ts-mode: a method call"))))

    ;; The language server, through Eglot.
    (require 'eglot)
    (require 'flymake)
    (let ((buffer (find-file-noselect file)))
      (with-current-buffer buffer
        (cairn-test-check (memq major-mode '(cairn-mode cairn-ts-mode)) "a .crn file opens in a Cairn mode")
        (let ((server (condition-case err
                          ;; What M-x eglot does, without the questions it would ask.
                          (progn (apply #'eglot (eglot--guess-contact)) (eglot-current-server))
                        (error (cairn-test-check nil (format "Eglot couldn't start the server: %S" err)) nil))))
          (when server
            (flymake-mode 1)
            (flymake-start)
            ;; Wait for the compiler's error to arrive.
            (let ((deadline (+ (float-time) 20)) diagnostics)
              (while (and (< (float-time) deadline) (not (setq diagnostics (flymake-diagnostics))))
                (accept-process-output nil 0.1)
                (flymake-start))
              (cairn-test-check diagnostics "no errors arrived through Eglot")
              (when diagnostics
                (let ((d (car diagnostics)))
                  (cairn-test-check (string-match-p "null" (flymake-diagnostic-text d)) "the error is the one about `null'")
                  (cairn-test-check (equal (buffer-substring (flymake-diagnostic-beg d) (flymake-diagnostic-end d)) "null")
                                    "the error is on `null'"))))
            ;; Hover, asked for the way Eglot asks.
            (goto-char (point-min))
            (search-forward "Double(Cell")
            (goto-char (+ (match-beginning 0) 2))
            (let* ((reply (jsonrpc-request server :textDocument/hover (eglot--TextDocumentPositionParams)))
                   (value (plist-get (plist-get reply :contents) :value)))
              (cairn-test-check (and value (string-match-p "int Double(int n)" value) (string-match-p "Twice the number" value))
                                "hover on a function"))
            (ignore-errors (eglot-shutdown server))))))))

(if cairn-test-failures
    (progn
      (princ (format "emacs: FAILED\n  %s\n" (mapconcat #'identity (reverse cairn-test-failures) "\n  ")))
      (kill-emacs 1))
  (princ (format "emacs: the modes work in Emacs %s.\n" emacs-version))
  (kill-emacs 0))
;;; emacs.test.el ends here
