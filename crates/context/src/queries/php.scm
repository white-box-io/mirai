(function_definition name: (name) @name parameters: (formal_parameters) @args) @function

(class_declaration name: (name) @name) @class
(interface_declaration name: (name) @name) @class
(trait_declaration name: (name) @name) @class
(enum_declaration name: (name) @name) @class

(method_declaration name: (name) @name parameters: (formal_parameters) @args) @method

(const_declaration (const_element (name) @name)) @const

(program
  (expression_statement
    (function_call_expression
      function: (name) @define_name
      arguments: (arguments . (argument (string (string_content) @name)))))
  @const
  (#eq? @define_name "define"))
