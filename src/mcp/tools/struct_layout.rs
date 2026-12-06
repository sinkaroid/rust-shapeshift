use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldInfo {
    pub name: String,
    pub type_name: String,
    pub size: usize,
    pub align: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StructLayoutAnalysis {
    pub struct_name: String,
    pub repr_mode: String,
    pub field_count: usize,
    pub original_size_bytes: usize,
    pub wasted_padding_bytes: usize,
    pub optimal_size_bytes: usize,
    pub memory_saved_percent: String,
    pub current_fields: Vec<String>,
    pub recommended_order: Vec<String>,
    pub false_sharing_warning: String,
    pub alignment_notes: Vec<String>,
}

pub fn analyze_struct_layout(struct_code: &str) -> StructLayoutAnalysis {
    let is_repr_c = struct_code.contains("#[repr(C") || struct_code.contains("#[repr(packed");
    let repr_mode = if is_repr_c {
        "#[repr(C)] (declaration field order locked)".to_string()
    } else {
        "#[repr(Rust)] (rustc auto-reorders fields for optimal packing)".to_string()
    };
    let (struct_name, fields) = parse_struct_code(struct_code);

    let (original_size, original_padding) = calculate_layout(&fields);

    // Optimize: Sort fields by alignment descending, then by size descending
    let mut optimized_fields = fields.clone();
    optimized_fields.sort_by(|a, b| b.align.cmp(&a.align).then_with(|| b.size.cmp(&a.size)));
    let (optimal_size, _optimal_padding) = calculate_layout(&optimized_fields);

    let saved_bytes = original_size.saturating_sub(optimal_size);
    let saved_percent = if original_size > 0 {
        format!(
            "{:.1}%",
            (saved_bytes as f64 / original_size as f64) * 100.0
        )
    } else {
        "0.0%".to_string()
    };

    let false_sharing = if optimal_size <= 64 {
        "Struct fits within a single 64-byte L1 cache line. If mutated concurrently across multi-core Tokio threads, add #[repr(align(64))] to prevent false-sharing cache thrashing.".to_string()
    } else {
        format!(
            "Struct spans multiple cache lines ({} bytes). Read/write fields should be separated into dedicated cache lines.",
            optimal_size
        )
    };

    let mut notes = Vec::new();
    if !is_repr_c && saved_bytes > 0 {
        notes.push(format!(
            "NOTE: Without #[repr(C)], rustc already packs #[repr(Rust)] structs automatically to ~{}B; reordering declaration improves readability or prepares for #[repr(C)]/FFI.",
            optimal_size
        ));
    }
    if original_padding > 0 {
        notes.push(format!(
            "Naive declaration-order padding would waste {} bytes.",
            original_padding
        ));
    }
    if saved_bytes > 0 {
        notes.push(format!(
            "Sorted field order reduces C-order layout by {} bytes per instance.",
            saved_bytes
        ));
    } else {
        notes.push("Field layout is already optimal for alignment padding.".to_string());
    }

    StructLayoutAnalysis {
        struct_name,
        repr_mode,
        field_count: fields.len(),
        original_size_bytes: original_size,
        wasted_padding_bytes: original_padding,
        optimal_size_bytes: optimal_size,
        memory_saved_percent: saved_percent,
        current_fields: fields
            .iter()
            .map(|f| {
                format!(
                    "{}: {} (size: {}B, align: {}B)",
                    f.name, f.type_name, f.size, f.align
                )
            })
            .collect(),
        recommended_order: optimized_fields
            .iter()
            .map(|f| format!("{}: {}", f.name, f.type_name))
            .collect(),
        false_sharing_warning: false_sharing,
        alignment_notes: notes,
    }
}

fn calculate_layout(fields: &[FieldInfo]) -> (usize, usize) {
    if fields.is_empty() {
        return (0, 0);
    }

    let mut offset = 0;
    let mut max_align = 1;
    let mut total_padding = 0;

    for f in fields {
        max_align = max_align.max(f.align);
        let rem = offset % f.align;
        if rem != 0 {
            let pad = f.align - rem;
            offset += pad;
            total_padding += pad;
        }
        offset += f.size;
    }

    // Trailing padding to align struct to max_align
    let rem = offset % max_align;
    if rem != 0 {
        let pad = max_align - rem;
        offset += pad;
        total_padding += pad;
    }

    (offset, total_padding)
}

fn parse_struct_code(code: &str) -> (String, Vec<FieldInfo>) {
    let mut struct_name = "AnonymousStruct".to_string();
    let mut fields = Vec::new();

    // 1. Extract struct name
    if let Some(pos) = code.find("struct ") {
        let after = &code[pos + 7..];
        let name_token = after
            .split(|c: char| c == '{' || c == '<' || c == ';' || c.is_whitespace())
            .find(|s| !s.is_empty())
            .unwrap_or("AnonymousStruct");
        struct_name = name_token.to_string();
    }

    // 2. Extract body between '{' and '}' if present
    let body = if let (Some(start), Some(end)) = (code.find('{'), code.rfind('}')) {
        if start < end {
            &code[start + 1..end]
        } else {
            code
        }
    } else {
        code
    };

    // 3. Split by commas, newlines, or semicolons
    for token in body.split([',', '\n', ';']) {
        let trimmed = token.trim();
        if trimmed.contains(':') && !trimmed.starts_with("//") {
            let parts: Vec<&str> = trimmed.splitn(2, ':').collect();
            if parts.len() == 2 {
                let name = parts[0].trim().trim_start_matches("pub").trim().to_string();
                let type_name = parts[1].trim().to_string();
                let (size, align) = infer_type_metrics(&type_name);
                fields.push(FieldInfo {
                    name,
                    type_name,
                    size,
                    align,
                });
            }
        }
    }

    (struct_name, fields)
}

fn infer_type_metrics(type_str: &str) -> (usize, usize) {
    let t = type_str.trim();
    match t {
        "bool" | "u8" | "i8" => (1, 1),
        "u16" | "i16" => (2, 2),
        "u32" | "i32" | "f32" | "char" => (4, 4),
        "u64" | "i64" | "f64" | "usize" | "isize" => (8, 8),
        "u128" | "i128" => (16, 16),
        "String" | "Vec<u8>" | "Vec<T>" => (24, 8), // 3 usize words
        s if s.starts_with('&') && s.contains('[') => (16, 8), // slice fat ptr: ptr + len
        "&str" => (16, 8),                          // fat pointer: ptr + len
        s if s.starts_with('&') || s.starts_with('*') => (8, 8), // single pointer
        s if s.starts_with("Box<") || s.starts_with("Arc<") || s.starts_with("Rc<") => (8, 8),
        s if s.starts_with("Option<NonZero") => (8, 8), // NonZero niche packing
        s if s.starts_with("Option<") => (16, 8),       // discriminant + padding + value
        s if s.starts_with("compact_str::CompactStr") || s.starts_with("CompactStr") => (24, 8),
        _ => (8, 8), // Default assumption for generic or composite reference
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_struct_padding_calculation() {
        let code = r#"
        struct BadLayout {
            a: bool,
            b: u64,
            c: u16,
            d: u64,
        }
        "#;
        let analysis = analyze_struct_layout(code);
        assert_eq!(analysis.struct_name, "BadLayout");
        assert_eq!(analysis.original_size_bytes, 32);
        assert_eq!(analysis.optimal_size_bytes, 24);
        assert_eq!(analysis.wasted_padding_bytes, 13);
    }

    #[test]
    fn test_optimal_struct_no_padding() {
        let code = r#"
        pub struct OptimalLayout {
            pub a: u64,
            pub b: u32,
            pub c: u16,
            pub d: u8,
            pub e: bool,
        }
        "#;
        let analysis = analyze_struct_layout(code);
        assert_eq!(analysis.original_size_bytes, 16);
        assert_eq!(analysis.optimal_size_bytes, 16);
    }

    #[test]
    fn test_distinguishes_repr_rust_vs_repr_c() {
        let rust_repr = analyze_struct_layout("struct Foo { a: bool, b: u64 }");
        assert!(rust_repr.repr_mode.contains("auto-reorders"));
        let c_repr = analyze_struct_layout("#[repr(C)]\nstruct Foo { a: bool, b: u64 }");
        assert!(c_repr.repr_mode.contains("repr(C)"));
    }
}
