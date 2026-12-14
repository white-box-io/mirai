(function_definition name: (identifier) @name parameters: (parameters) @args) @function

(class_definition name: (identifier) @name) @class

(module
  (expression_statement
    (assignment left: (identifier) @name) @const)
  (#match? @name "^[A-Z][A-Z0-9_]*$"))
