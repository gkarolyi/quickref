; tree-sitter-kotlin-ng ships the grammar without highlight queries.
[(line_comment) (block_comment) (shebang)] @comment
[(string_literal) (multiline_string_literal) (character_literal)] @string
(escape_sequence) @escape
[(number_literal) (float_literal)] @number
((identifier) @constant.builtin (#any-of? @constant.builtin "true" "false" "null"))
((identifier) @keyword (#any-of? @keyword "break" "continue"))
[(this_expression) (super_expression)] @variable.builtin

(function_declaration name: (identifier) @function)
(call_expression . (identifier) @function.call)
(call_expression . (navigation_expression (identifier) @function.call .))
(navigation_expression (identifier) @property .)
(class_declaration name: (identifier) @type)
(object_declaration name: (identifier) @type)
(user_type (identifier) @type)
(type_parameter (identifier) @type)
(annotation) @attribute
(label) @label

[
  "package" "import" "class" "interface" "object" "companion" "constructor"
  "init" "fun" "val" "var" "get" "set" "typealias" "by" "where" "in" "out"
  "if" "else" "when" "while" "for" "do" "return" "return@"
  "try" "catch" "finally" "throw" "is" "!is" "!in" "as" "as?"
  (class_modifier) (function_modifier) (property_modifier) (visibility_modifier)
  (inheritance_modifier) (member_modifier) (parameter_modifier) (reification_modifier)
  (platform_modifier)
] @keyword

[
  "=" "+" "-" "*" "/" "%" "++" "--" "+=" "-=" "*=" "/=" "%=" "->" ".." "..<"
  "<" "<=" ">" ">=" "==" "!=" "===" "!==" "!" "!!" "&&" "||" "?." "?:" "::"
] @operator
