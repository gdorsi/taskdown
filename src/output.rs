use crate::dates::format_short_date;
use crate::model::Task;

pub fn render_tasks(tasks: &[&Task]) -> String {
    if tasks.is_empty() {
        return "No tasks found.\n".to_string();
    }

    let headers = [
        "ID",
        "Status",
        "Pri",
        "Project",
        "Due",
        "Tags",
        "Description",
    ];
    let rows: Vec<Vec<String>> = tasks
        .iter()
        .map(|task| {
            vec![
                task.short_id().to_string(),
                task.status.to_string(),
                task.priority
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                task.project.clone().unwrap_or_default(),
                format_short_date(task.due),
                task.tags.join(","),
                task.description.clone(),
            ]
        })
        .collect();

    let widths: Vec<usize> = headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            rows.iter()
                .map(|row| row[index].len())
                .fold(header.len(), usize::max)
        })
        .collect();

    let mut output = String::new();
    output.push_str(&format_row(&headers, &widths));
    output.push_str(&format_separator(&widths));
    for row in &rows {
        output.push_str(&format_row(
            &[
                row[0].as_str(),
                row[1].as_str(),
                row[2].as_str(),
                row[3].as_str(),
                row[4].as_str(),
                row[5].as_str(),
                row[6].as_str(),
            ],
            &widths,
        ));
    }
    output
}

fn format_row<const N: usize>(cells: &[&str; N], widths: &[usize]) -> String {
    let mut row = String::new();
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            row.push_str("  ");
        }
        row.push_str(cell);
        let padding = widths[index].saturating_sub(cell.len());
        row.push_str(&" ".repeat(padding));
    }
    row.push('\n');
    row
}

fn format_separator(widths: &[usize]) -> String {
    let mut row = String::new();
    for (index, width) in widths.iter().enumerate() {
        if index > 0 {
            row.push_str("  ");
        }
        row.push_str(&"-".repeat(*width));
    }
    row.push('\n');
    row
}
