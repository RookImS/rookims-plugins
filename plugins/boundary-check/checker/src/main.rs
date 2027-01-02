//! 명령을 받아 아래의 경계에 일을 시키고, 결과와 종료 코드를 내보낸다.

mod command_output;

use std::error::Error;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use boundary_check::actual_uses::code_uses::uses_in_code;
use boundary_check::actual_uses::use_list::uses::UseList;
use boundary_check::declared_structure::access::structure::Structure;
use boundary_check::declared_structure::declaration_files::settings::SETTINGS_FILE;
use boundary_check::declared_structure::declaration_problem::DeclarationProblem;
use boundary_check::declared_structure::declarations::{DeclarationError, Declarations};
use boundary_check::declared_structure::overview::{structure_diagram, structure_record};
use boundary_check::project_files::files::{ProjectFiles, find_project, read_text_at};
use boundary_check::project_files::project_path::ProjectPath;
use boundary_check::violations::check::{Snapshot, check, declaration_findings, is_finding_code, new_since};
use boundary_check::violations::finding::{Finding, FindingKind, MessageError};
use clap::{Parser, Subcommand};

use crate::command_output::{Format, Output};

/// 막을 것이 있을 때의 종료 코드.
const VIOLATIONS_FOUND: u8 = 1;
/// 검사를 하지 못했을 때의 종료 코드. clap도 인자가 틀리면 이 값으로 끝낸다.
const COULD_NOT_RUN: u8 = 2;
/// 막을 것은 없고 판정하지 못한 곳만 남았을 때의 종료 코드.
const LEFT_UNJUDGED: u8 = 3;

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
    #[command(about = "Find where the declarations and the code break the rules")]
    Check {
        #[arg(
            long,
            help = "JSON list of what the code in other languages uses, or `-` to read it from standard input"
        )]
        uses: Option<PathBuf>,
        #[arg(long, conflicts_with = "uses", help = "Check only the interface files and the settings")]
        declarations_only: bool,
        #[arg(
            long,
            value_name = "COMMIT",
            conflicts_with = "uses",
            help = "Show only what is new since this commit, or since the current branch parted from it"
        )]
        since: Option<String>,
        #[arg(
            long,
            value_name = "KIND",
            help = "Show only the findings of this kind, such as type_not_written, one by one"
        )]
        only: Option<String>,
    },
    #[command(about = "Print the structure record made from the interface files")]
    Record {
        #[arg(long, help = "Save it to the top boundary instead of printing it")]
        write: bool,
    },
    #[command(about = "Print a Mermaid diagram of the boundaries and their relations")]
    Diagram,
    #[command(about = "Show what to read before editing each FILE and which files of other boundaries it may use")]
    Usable {
        #[arg(required = true, value_name = "FILE", help = "Files, from the project directory")]
        files: Vec<PathBuf>,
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
    if let Command::Check { only: Some(kind), .. } = &cli.command
        && !is_finding_code(kind)?
    {
        return Err(output.no_kind(kind).into());
    }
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
    if !matches!(cli.command, Command::Check { .. }) {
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
        Command::Check { uses, declarations_only, since, only } => {
            let list = if *declarations_only {
                None
            } else {
                let mut list = uses.as_deref().map(read_uses).transpose()?.unwrap_or_default();
                list.extend(uses_of(&files, structure));
                Some(list)
            };
            let mut findings = check(&files, &declarations, list.as_ref())?;
            // 읽을 수 없는 선언이 있으면 나머지를 판정하지 않으므로, 고른 종류가 없는 것이 아니라 아직 모르는 것이다.
            let is_judged = declarations.unreadable().next().is_none();
            let only = only.as_ref().filter(|_| is_judged);
            findings.retain(|finding| only.is_none_or(|kind| finding.code == *kind));
            let all = findings.len();
            if let Some(commit) = since {
                let now = Snapshot { files: &files, declarations: &declarations, uses: list.as_ref() };
                findings = found_since(commit, findings, now, &output)?;
            }
            let text = if only.is_some() { output.each_finding(&findings)? } else { output.findings(&findings)? };
            print!("{text}{}", output.left_out(all - findings.len(), since.as_deref()));
            return Ok(exit_code(&findings));
        }
        Command::Record { write: false } => print!("{}", structure_record::render(structure)?),
        Command::Record { write: true } => {
            let place = structure_record::path(structure);
            files.write_text(&place, &structure_record::render(structure)?)?;
            println!("{place}");
        }
        Command::Diagram => print!("{}", structure_diagram::render(structure)?),
        Command::Usable { files: asked } => {
            let place = |file: &Path| files.locate(file).or_else(|| files.vacant(file));
            let asked: Vec<_> = asked.iter().map(|file| (file.as_path(), place(file))).collect();
            print!("{}", output.usable(&files, &declarations, &asked)?);
        }
        Command::Scope { file } => {
            let place = files.locate(file).ok_or_else(|| output.no_file(file))?;
            print!("{}", output.scope(&declarations, &place)?);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// 코드가 쓰는 것. `structure`에 적힌 상태의 이름이 나오는 곳도 찾는다.
fn uses_of(files: &ProjectFiles, structure: &Structure) -> UseList {
    let states = structure.boundaries().flat_map(|(_, interface)| interface.owned_state.keys().cloned());
    uses_in_code(files, &states.collect())
}

/// `now`의 검사 결과 `found` 가운데, 지금 커밋과 `commit`이 갈라진 커밋에는 없던 것. 그 커밋의 상태를 다 알 수 없으면 표준 오류에 알린다.
fn found_since(
    commit: &str,
    found: Vec<Finding>,
    now: Snapshot<'_>,
    output: &Output,
) -> Result<Vec<Finding>, Box<dyn Error>> {
    let files = now.files.at_merge_base(commit, SETTINGS_FILE)?;
    for repository in files.unknown_repositories() {
        eprintln!("boundary-check: {}", output.repository_unknown(repository, commit));
    }
    // 검사 설정이 없었으면 적용할 규칙도 없었으므로, 위반도 없었던 것으로 본다.
    if !files.has_file(&ProjectPath::project().file(SETTINGS_FILE)) {
        return Ok(found);
    }
    let unreadable = || eprintln!("boundary-check: {}", output.declarations_unreadable(commit));
    let declarations = match Declarations::read(&files) {
        Ok(declarations) => declarations,
        Err(DeclarationError::Settings(_)) => {
            unreadable();
            return Ok(found);
        }
        Err(error) => return Err(error.into()),
    };
    if declarations.unreadable().next().is_some() {
        unreadable();
    }
    let uses = now.uses.map(|_| uses_of(&files, &declarations.structure));
    Ok(new_since(found, now, Snapshot { files: &files, declarations: &declarations, uses: uses.as_ref() })?)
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

fn read_uses(place: &Path) -> Result<UseList, Box<dyn Error>> {
    let mut text = String::new();
    if place == Path::new("-") {
        io::stdin().read_to_string(&mut text)?;
    } else {
        text = read_text_at(place)?;
    }
    Ok(UseList::from_json(&text).map_err(|error| format!("{}: {error}", place.display()))?)
}

fn exit_code(findings: &[Finding]) -> ExitCode {
    match findings.iter().map(|finding| finding.kind).min() {
        Some(FindingKind::Violation) => ExitCode::from(VIOLATIONS_FOUND),
        Some(FindingKind::Unjudged) => ExitCode::from(LEFT_UNJUDGED),
        Some(FindingKind::Notice) | None => ExitCode::SUCCESS,
    }
}
