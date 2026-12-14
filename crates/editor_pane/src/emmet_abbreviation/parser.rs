#[derive(Debug, Clone)]
pub(super) struct Element {
    pub(super) tag: String,
    pub(super) classes: Vec<String>,
    pub(super) id: Option<String>,
    pub(super) attributes: Vec<(String, String)>,
    pub(super) text: String,
    pub(super) count: usize,
    pub(super) children: Vec<Element>,
    pub(super) implicit_tag: bool,
    pub(super) wrap_lines: Option<Vec<String>>,  // For wrap mode
}

pub(super) struct RenderContext {
    pub(super) jsx: bool,
}

pub(super) struct Parser {
    input: Vec<char>,
    pos: usize,
}

impl Parser {
    pub(super) fn new(input: &str) -> Self {
        Parser {
            input: input.chars().collect(),
            pos: 0,
        }
    }

    fn current(&self) -> Option<char> {
        if self.pos < self.input.len() {
            Some(self.input[self.pos])
        } else {
            None
        }
    }

    fn advance(&mut self) {
        self.pos += 1;
    }

    fn skip_whitespace(&mut self) {
        while self.current().map_or(false, |c| c.is_whitespace()) {
            self.advance();
        }
    }

    pub(super) fn parse_list(&mut self) -> Option<Vec<Element>> {
        // Parse the top level, handling siblings (+) and depth (>, ^)
        let mut stack: Vec<Vec<Element>> = vec![Vec::new()];
        
        loop {
            self.skip_whitespace();
            if self.current().is_none() {
                break;
            }

            let elem = self.parse_item()?;
            if stack.is_empty() {
                stack.push(Vec::new());
            }
            stack.last_mut().unwrap().push(elem);

            self.skip_whitespace();
            match self.current() {
                Some('+') => {
                    self.advance();
                    // Sibling at current level
                }
                Some('>') => {
                    self.advance();
                    // Child: take last element and push a new child level
                    if let Some(last_level) = stack.last_mut() {
                        let _ = last_level.last_mut();
                        stack.push(Vec::new());
                    }
                }
                Some('^') => {
                    // Climb up one level
                    self.advance();
                    while self.current() == Some('^') {
                        self.advance();
                    }
                    // Pop the current level and attach to parent
                    if stack.len() > 1 {
                        let children = stack.pop().unwrap();
                        if let Some(last_level) = stack.last_mut() {
                            if let Some(parent) = last_level.last_mut() {
                                parent.children.extend(children);
                            }
                        }
                    }
                }
                None => break,
                _ => return None,
            }
        }

        // Collapse all levels into the first level
        while stack.len() > 1 {
            let children = stack.pop().unwrap();
            if let Some(last_level) = stack.last_mut() {
                if let Some(parent) = last_level.last_mut() {
                    parent.children.extend(children);
                }
            }
        }

        Some(stack.pop().unwrap_or_default())
    }

    fn parse_item(&mut self) -> Option<Element> {
        self.skip_whitespace();
        if self.current() == Some('(') {
            self.advance();
            // Parse the contents of the group as a mini list
            let mut sub_stack: Vec<Vec<Element>> = vec![Vec::new()];
            
            loop {
                self.skip_whitespace();
                if self.current() == Some(')') {
                    self.advance();
                    break;
                }
                
                let elem = self.parse_element()?;
                if sub_stack.is_empty() {
                    sub_stack.push(Vec::new());
                }
                sub_stack.last_mut().unwrap().push(elem);

                self.skip_whitespace();
                match self.current() {
                    Some('+') => {
                        self.advance();
                        // Sibling
                    }
                    Some('>') => {
                        self.advance();
                        // Child: start a new level
                        if let Some(last_level) = sub_stack.last_mut() {
                            if let Some(_parent) = last_level.last_mut() {
                                sub_stack.push(Vec::new());
                            }
                        }
                    }
                    Some('^') => {
                        while self.current() == Some('^') {
                            self.advance();
                        }
                        // Climb up: pop current level and attach to parent
                        if sub_stack.len() > 1 {
                            let children = sub_stack.pop().unwrap();
                            if let Some(last_level) = sub_stack.last_mut() {
                                if let Some(parent) = last_level.last_mut() {
                                    parent.children.extend(children);
                                }
                            }
                        }
                    }
                    Some(')') => {}
                    _ => return None,
                }
            }

            // Collapse levels and extract the root element
            while sub_stack.len() > 1 {
                let children = sub_stack.pop().unwrap();
                if let Some(last_level) = sub_stack.last_mut() {
                    if let Some(parent) = last_level.last_mut() {
                        parent.children.extend(children);
                    }
                }
            }

            // The group should have one root element now
            let root_elements = sub_stack.pop().unwrap_or_default();
            if root_elements.len() != 1 {
                return None;
            }
            
            let mut group_elem = root_elements.into_iter().next()?;

            // Check for group multiplier *N
            if self.current() == Some('*') {
                self.advance();
                let count = self.parse_number()?;
                group_elem.count = count;
            }

            return Some(group_elem);
        }

        self.parse_element()
    }

    fn parse_element(&mut self) -> Option<Element> {
        self.skip_whitespace();

        // Parse tag name
        let mut tag = String::new();
        while let Some(c) = self.current() {
            if c.is_ascii_alphanumeric() || c == '-' {
                tag.push(c);
                self.advance();
            } else {
                break;
            }
        }

        let tag_was_empty = tag.is_empty();
        
        let mut classes = Vec::new();
        let mut id = None;
        let mut attributes = Vec::new();
        let mut text = String::new();

        // Parse classes, ids, attributes, text
        loop {
            match self.current() {
                Some('.') => {
                    self.advance();
                    if let Some(class) = self.parse_identifier() {
                        classes.push(class);
                    }
                }
                Some('#') => {
                    self.advance();
                    if let Some(id_val) = self.parse_identifier() {
                        id = Some(id_val);
                    }
                }
                Some('[') => {
                    self.advance();
                    let attrs = self.parse_attributes()?;
                    attributes.extend(attrs);
                    if self.current() == Some(']') {
                        self.advance();
                    } else {
                        return None;
                    }
                }
                Some('{') => {
                    self.advance();
                    text = self.parse_text()?;
                    if self.current() == Some('}') {
                        self.advance();
                    } else {
                        return None;
                    }
                }
                Some('$') => {
                    // Handle $$ or $ as shorthand for text numbering
                    let mut dollar_text = String::new();
                    while self.current() == Some('$') {
                        dollar_text.push('$');
                        self.advance();
                    }
                    text = dollar_text;
                }
                Some('*') => break,
                _ => break,
            }
        }

        // Parse count multiplier
        let count = if self.current() == Some('*') {
            self.advance();
            self.parse_number().unwrap_or(1)  // Default to 1 if no number after *
        } else {
            1
        };

        if tag.is_empty() {
            tag = "div".to_string();
        }

        let implicit = tag == "div" && tag_was_empty;

        Some(Element {
            tag,
            classes,
            id,
            attributes,
            text,
            count,
            children: Vec::new(),
            implicit_tag: implicit,
            wrap_lines: None,
        })
    }

    fn parse_identifier(&mut self) -> Option<String> {
        let mut result = String::new();
        while let Some(c) = self.current() {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '$' {
                result.push(c);
                self.advance();
            } else {
                break;
            }
        }
        if result.is_empty() {
            None
        } else {
            Some(result)
        }
    }

    fn parse_attributes(&mut self) -> Option<Vec<(String, String)>> {
        let mut attrs = Vec::new();
        loop {
            if self.current() == Some(']') {
                break;
            }
            self.skip_whitespace();
            let name = self.parse_identifier()?;
            self.skip_whitespace();

            let value = if self.current() == Some('=') {
                self.advance();
                self.skip_whitespace();
                if self.current() == Some('"') {
                    self.advance();
                    let mut val = String::new();
                    while let Some(c) = self.current() {
                        if c == '"' {
                            self.advance();
                            break;
                        }
                        val.push(c);
                        self.advance();
                    }
                    val
                } else if self.current() == Some('\'') {
                    self.advance();
                    let mut val = String::new();
                    while let Some(c) = self.current() {
                        if c == '\'' {
                            self.advance();
                            break;
                        }
                        val.push(c);
                        self.advance();
                    }
                    val
                } else {
                    let mut val = String::new();
                    while let Some(c) = self.current() {
                        if c == ']' || c.is_whitespace() {
                            break;
                        }
                        val.push(c);
                        self.advance();
                    }
                    val
                }
            } else {
                String::new()
            };

            attrs.push((name, value));
            self.skip_whitespace();
            if self.current() == Some(' ') || self.current() == Some('\t') {
                self.advance();
            }
        }
        Some(attrs)
    }

    fn parse_text(&mut self) -> Option<String> {
        let mut result = String::new();
        while let Some(c) = self.current() {
            if c == '}' {
                break;
            }
            result.push(c);
            self.advance();
        }
        Some(result)
    }

    fn parse_number(&mut self) -> Option<usize> {
        let mut num = String::new();
        while let Some(c) = self.current() {
            if c.is_ascii_digit() {
                num.push(c);
                self.advance();
            } else {
                break;
            }
        }
        if num.is_empty() {
            None
        } else {
            num.parse().ok()
        }
    }
}
