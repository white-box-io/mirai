use super::*;

pub(super) fn get_implicit_tag(parent: &str) -> String {
    match parent {
        "ul" | "ol" => "li".to_string(),
        "table" | "tbody" | "thead" | "tfoot" => "tr".to_string(),
        "tr" => "td".to_string(),
        "select" | "optgroup" => "option".to_string(),
        _ => "div".to_string(),
    }
}

pub(super) fn find_last_element_mut(elements: &mut [Element]) -> Option<&mut Element> {
    if elements.is_empty() {
        return None;
    }
    let mut elem = &mut elements[elements.len() - 1];
    loop {
        if elem.children.is_empty() {
            return Some(elem);
        }
        let children_len = elem.children.len();
        elem = &mut elem.children[children_len - 1];
    }
}

pub(super) fn render_elements_with_parent(elements: &[Element], depth: usize, indent: &str, context: &RenderContext, parent_tag: &str) -> String {
    let mut lines = Vec::new();
    for element in elements {
        for repeat_index in 0..element.count {
            let item_number = repeat_index + 1;
            lines.push(render_element_with_parent(element, depth, indent, context, parent_tag, item_number));
        }
    }
    lines.join("\n")
}

pub(super) fn render_element_with_parent(element: &Element, depth: usize, indent: &str, context: &RenderContext, parent_tag: &str, item_number: usize) -> String {
    let line_indent = indent.repeat(depth);
    
    // Resolve implicit tag if element was auto-defaulted
    let resolved_tag = if element.implicit_tag {
        get_implicit_tag(parent_tag).to_string()
    } else {
        element.tag.clone()
    };
    
    let tag = &resolved_tag;
    
    let mut attributes = String::new();

    if let Some(id) = &element.id {
        let processed_id = process_numbering(id, item_number);
        attributes.push_str(&format!(" id=\"{}\"", processed_id));
    }

    if !element.classes.is_empty() {
        let class_name = if context.jsx { "className" } else { "class" };
        let classes: Vec<String> = element.classes.iter().map(|c| process_numbering(c, item_number)).collect();
        attributes.push_str(&format!(" {}=\"{}\"", class_name, classes.join(" ")));
    }

    for (name, value) in &element.attributes {
        let attr_name = if context.jsx && name == "for" { "htmlFor" } else { name };
        let processed_value = process_numbering(value, item_number);
        if processed_value.is_empty() {
            attributes.push_str(&format!(" {}", attr_name));
        } else {
            attributes.push_str(&format!(" {}=\"{}\"", attr_name, processed_value));
        }
    }

    if VOID_TAGS.contains(&tag.as_str()) {
        return format!("{}<{}{}>", line_indent, tag, attributes);
    }

    if element.children.is_empty() {
        let wrapped_line = element.wrap_lines.as_ref().and_then(|lines| lines.get(item_number - 1));
        let body = if let Some(line) = wrapped_line {
            line.clone()
        } else if element.text.is_empty() {
            "$0".to_string()
        } else { 
            process_numbering(&element.text, item_number)
        };
        return format!("{}<{}{}>{}</{}>", line_indent, tag, attributes, body, tag);
    }

    let children = render_elements_with_parent(&element.children, depth + 1, indent, context, tag);
    format!("{}<{}{}>\n{}\n{}</{}>", line_indent, tag, attributes, children, line_indent, tag)
}

pub(super) fn process_numbering(text: &str, item_number: usize) -> String {
    if text.contains("$$") {
        text.replace("$$", &format!("{:02}", item_number))
    } else if text.contains('$') {
        text.replace('$', &item_number.to_string())
    } else {
        text.to_string()
    }
}
