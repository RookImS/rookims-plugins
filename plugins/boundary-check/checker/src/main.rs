//! 명령을 받아 아래의 경계에 일을 시키고, 결과와 종료 코드를 내보낸다.

mod command_output;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use boundary_check::declared_structure::declaration_files::settings::SETTINGS_FILE;
use boundary_check::declared_structure::declaration_problem::DeclarationProblem;
use boundary_check::declared_structure::declarations::{DeclarationError, Declarations};
use boundary_check::declared_structure::overview::{structure_diagram, structure_record};
use boundary_check::project_files::files::{ProjectFiles, find_project};
use boundary_check::project_files::project_path::ProjectPath;
use boundary_check::violations::check::declaration_findings;
use boundary_check::violations::finding::{Finding, FindingKind, MessageError};
use clap::{Parser, Subcommand};

use crate::command_output::{Format, Output};

/// 막을 것이 있을 때의 종료 코드.
const VIOLATIONS_FOUND: u8 = 1;
/// 검사를 하지 못했을 때의 종료 코드. clap도 인자가 틀리면 이 값으로 끝낸다.
const COULD_NOT_RUN: u8 = 2;

#[derive(Parser)]
#[command(about = "Checks that a codebase follows the directory boundary rules", version)]
struct Cli {
    #[arg(long, global = true, help = "Project directory [default: the closest one upward with boundary-check.toml]")]
    project: Option<PathBuf>,
    #[arg(long, global = true, value_enum, default_value_t, help = "How to print the result")]
    format: Format,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Find where the declarations break the rules")]
    Check,
    #[command(about = "Print the structure record made from the interface files")]
    Record {
        #[arg(long, help = "Save it to the top boundary instead of printing it")]
        write: bool,
    },
    #[command(about = "Print a Mermaid diagram of the boundaries and their relations")]
    Diagram,
    #[command(about = "Show what to read before editing FILE and which files of other boundaries it may use")]
    Usable {
        #[arg(help = "A file, from the project directory")]
        file: PathBuf,
    },
    #[command(about = "Show where to look for code that a change in FILE can affect")]
    Scope {
        #[arg(help = "A file, from the project directory")]
        file: PathBuf,
    },
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("boundary-check: {error}");
            ExitCode::from(COULD_NOT_RUN)
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode, Box<dyn Error>> {
    let output = Output::new(cli.format)?;
    let project = match &cli.project {
        Some(project) => project.clone(),
        None => find_project(Path::new("."), SETTINGS_FILE).ok_or_else(|| output.no_project())?,
    };
    let files = ProjectFiles::scan(&project, SETTINGS_FILE)?;
    let declarations = match Declarations::read(&files) {
        Ok(declarations) => declarations,
        Err(DeclarationError::Settings(problems)) => return could_not_run(&output, &problems),
        Err(error) => return Err(error.into()),
    };
    if !matches!(cli.command, Command::Check) {
        // 구조를 다 알지 못한 채로 답하면, 틀린 답이 맞는 것처럼 보인다.
        let unreadable: Vec<DeclarationProblem> = declarations.unreadable().cloned().collect();
        if !unreadable.is_empty() {
            return could_not_run(&output, &unreadable);
        }
        if has_problems(&declarations)? {
            eprintln!("boundary-check: {}", output.declaration_problems());
        }
    }
    let structure = &declarations.structure;
    match &cli.command {
        Command::Check => {
            let findings = declaration_findings(&declarations.problems)?;
            print!("{}", output.findings(&findings)?);
            return Ok(exit_code(&findings));
        }
        Command::Record { write: false } => print!("{}", structure_record::render(structure)?),
        Command::Record { write: true } => {
            let place = structure_record::path(structure);
            files.write_text(&place, &structure_record::render(structure)?)?;
            println!("{place}");
        }
        Command::Diagram => print!("{}", structure_diagram::render(structure)?),
        Command::Usable { file } => print!("{}", output.usable(&files, structure, &locate(&files, file, &output)?)?),
        Command::Scope { file } => print!("{}", output.scope(&declarations, &locate(&files, file, &output)?)?),
    }
    Ok(ExitCode::SUCCESS)
}

/// 명령을 실행하지 못하게 한 선언의 문제를 알리고 끝낸다.
fn could_not_run(output: &Output, problems: &[DeclarationProblem]) -> Result<ExitCode, Box<dyn Error>> {
    print!("{}", output.findings(&declaration_findings(problems)?)?);
    Ok(ExitCode::from(COULD_NOT_RUN))
}

/// 고쳐야 할 선언이 있는지. 구조 기록의 문제는 `record`로 푸는 것이라 넣지 않는다.
fn has_problems(declarations: &Declarations) -> Result<bool, MessageError> {
    let record = structure_record::path(&declarations.structure);
    let findings = declaration_findings(&declarations.problems)?;
    Ok(findings.iter().any(|finding| finding.kind == FindingKind::Violation && finding.file != record))
}

fn locate(files: &ProjectFiles, file: &Path, output: &Output) -> Result<ProjectPath, String> {
    files.locate(file).ok_or_else(|| output.no_file(file))
}

fn exit_code(findings: &[Finding]) -> ExitCode {
    match findings.iter().map(|finding| finding.kind).min() {
        Some(FindingKind::Violation) => ExitCode::from(VIOLATIONS_FOUND),
        Some(FindingKind::Notice) | None => ExitCode::SUCCESS,
    }
}
