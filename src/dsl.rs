use tsugi::PatchOp;

pub enum BatchStep {
    Op(PatchOp),
}

fn join_lines(lines: &[&str]) -> String {
    lines.join("\n")
}

fn join_block(lines: &[&str]) -> String {
    if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    }
}

fn find_marker(lines: &[&str], start: usize, marker: &str) -> Option<usize> {
    lines[start..]
        .iter()
        .position(|ln| *ln == marker)
        .map(|rel| start + rel)
}

fn parse_pb1_op(lines: &[&str], idx: usize, path: String) -> Result<(BatchStep, usize), String> {
    let line = lines[idx];
    let parts: Vec<&str> = line.split_whitespace().collect();
    if (parts[0] == "R" || parts[0] == "R*") && parts.len() == 3 {
        let old_n: usize = parts[1]
            .parse()
            .map_err(|_| format!("pb1 line {}: invalid old count", idx + 1))?;
        let new_n: usize = parts[2]
            .parse()
            .map_err(|_| format!("pb1 line {}: invalid new count", idx + 1))?;
        let mid = idx + 1 + old_n;
        let end = mid + new_n;
        if end > lines.len() {
            return Err(format!("pb1 line {}: truncated R block", idx + 1));
        }
        let op = PatchOp::ReplaceExact {
            path,
            old: join_lines(&lines[idx + 1..mid]),
            new: join_lines(&lines[mid..end]),
            allow_multiple: parts[0] == "R*",
        };
        return Ok((BatchStep::Op(op), end));
    }
    if parts[0] == "W" && parts.len() == 2 {
        let n: usize = parts[1]
            .parse()
            .map_err(|_| format!("pb1 line {}: invalid line count", idx + 1))?;
        let end = idx + 1 + n;
        if end > lines.len() {
            return Err(format!("pb1 line {}: truncated W block", idx + 1));
        }
        let op = PatchOp::WriteFile {
            path,
            content: join_lines(&lines[idx + 1..end]),
        };
        return Ok((BatchStep::Op(op), end));
    }
    Err(format!("pb1 line {}: unsupported op '{line}'", idx + 1))
}

fn parse_pb2_op(lines: &[&str], idx: usize, path: String) -> Result<(BatchStep, usize), String> {
    let line = lines[idx];
    if let Some(spec) = tsugi::opcode_table::lookup_core_opcode(line) {
        if spec.action == tsugi::opcode_table::CoreOpcodeAction::EnsureImport {
            let imp = &line[spec.prefix.len()..];
            let op = PatchOp::EnsureImport {
                path,
                line: imp.trim().to_string(),
            };
            return Ok((BatchStep::Op(op), idx + 1));
        }
    }
    if let Some(spec) = tsugi::opcode_table::lookup_core_opcode(line).filter(|s| {
        s.action == tsugi::opcode_table::CoreOpcodeAction::WriteFile && line == s.prefix
    }) {
        let marker = spec.terminator.unwrap_or(">>>");
        let end = find_marker(lines, idx + 1, marker)
            .ok_or_else(|| format!("pb2 line {}: unterminated W << block", idx + 1))?;
        let op = PatchOp::WriteFile {
            path,
            content: join_block(&lines[idx + 1..end]),
        };
        return Ok((BatchStep::Op(op), end + 1));
    }
    if tsugi::opcode_table::lookup_core_opcode(line).is_some_and(|s| {
        s.action == tsugi::opcode_table::CoreOpcodeAction::ReplaceBlock && line == s.prefix
    }) {
        let mid = find_marker(lines, idx + 1, "===")
            .ok_or_else(|| format!("pb2 line {}: missing === in R << block", idx + 1))?;
        let end = find_marker(lines, mid + 1, ">>>")
            .ok_or_else(|| format!("pb2 line {}: unterminated R << block", idx + 1))?;
        let op = PatchOp::ReplaceExact {
            path,
            old: join_lines(&lines[idx + 1..mid]),
            new: join_lines(&lines[mid + 1..end]),
            allow_multiple: line.starts_with("R*"),
        };
        return Ok((BatchStep::Op(op), end + 1));
    }
    Err(format!("pb2 line {}: unsupported op '{line}'", idx + 1))
}

pub fn parse_stream(payload: &str, v2: bool) -> Result<Vec<BatchStep>, String> {
    let lines: Vec<&str> = payload.split('\n').collect();
    let mut cur_file: Option<String> = None;
    let mut steps = Vec::new();
    let mut idx = 0usize;
    while idx < lines.len() {
        let line = lines[idx];
        if line.is_empty() {
            idx += 1;
            continue;
        }
        if let Some(rest) = line.strip_prefix("@ ") {
            cur_file = Some(rest.trim().to_string());
            idx += 1;
            continue;
        }
        let path = cur_file
            .clone()
            .ok_or_else(|| format!("line {}: operation before '@ <file>'", idx + 1))?;
        let (step, next) = if v2 {
            parse_pb2_op(&lines, idx, path)?
        } else {
            parse_pb1_op(&lines, idx, path)?
        };
        steps.push(step);
        idx = next;
    }
    Ok(steps)
}
