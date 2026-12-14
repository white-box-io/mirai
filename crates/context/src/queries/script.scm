(function_declaration name: (identifier) @name parameters: (formal_parameters) @args) @function
(generator_function_declaration name: (identifier) @name parameters: (formal_parameters) @args) @function

(class_declaration name: (type_identifier) @name) @class
(abstract_class_declaration name: (type_identifier) @name) @class
(interface_declaration name: (type_identifier) @name) @class
(enum_declaration name: (identifier) @name) @class
(type_alias_declaration name: (type_identifier) @name) @class

(method_definition name: [(property_identifier) (private_property_identifier)] @name parameters: (formal_parameters) @args) @method

(public_field_definition
  name: [(property_identifier) (private_property_identifier)] @name
  value: [(arrow_function parameters: (formal_parameters) @args) (function_expression parameters: (formal_parameters) @args)]) @method

(variable_declarator
  name: (identifier) @name
  value: (arrow_function parameters: (formal_parameters) @args)) @function

(variable_declarator
  name: (identifier) @name
  value: (arrow_function parameter: (identifier) @args)) @function

(variable_declarator
  name: (identifier) @name
  value: (function_expression parameters: (formal_parameters) @args)) @function

(program
  [(lexical_declaration (variable_declarator name: (identifier) @name) @const)
   (export_statement declaration: (lexical_declaration (variable_declarator name: (identifier) @name) @const))]
  (#match? @name "^[A-Z][A-Z0-9_]*$"))
