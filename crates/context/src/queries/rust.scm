(function_item name: (identifier) @name parameters: (parameters) @args) @function
(function_signature_item name: (identifier) @name parameters: (parameters) @args) @function

(impl_item body: (declaration_list (function_item name: (identifier) @name parameters: (parameters) @args) @method))
(trait_item body: (declaration_list [
  (function_item name: (identifier) @name parameters: (parameters) @args)
  (function_signature_item name: (identifier) @name parameters: (parameters) @args)] @method))

(struct_item name: (type_identifier) @name) @class
(enum_item name: (type_identifier) @name) @class
(union_item name: (type_identifier) @name) @class
(trait_item name: (type_identifier) @name) @class

(const_item name: (identifier) @name) @const
(static_item name: (identifier) @name) @const
