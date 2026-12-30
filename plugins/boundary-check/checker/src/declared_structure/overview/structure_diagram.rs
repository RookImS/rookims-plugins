//! 구조도. 경계, 관계, 계약, 숨은 관계를 Mermaid로 그린다(규칙 2.3절).

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::interface::{HiddenSide, PublicList, Relation, RelationUser};
use crate::project_files::project_path::ProjectPath;

const LEGEND: &str = "\
%% solid line: may use the published files of the other boundary (`**`: so may everything below it)
%% `*` after a name: open to every sibling    dotted line: hidden relation    hexagon: contract
";

/// 구조도의 글을 만든다.
///
/// - 코드를 쓰는 관계는 실선이고, 하위까지 여는 선언(`order/**`)이면 선에 `**`를 적는다.
/// - `*`로 연 경계는 선을 그리지 않고, 이름 옆에 `*`를 적고 둥근 상자로 그린다.
/// - 숨은 관계는 점선이다. 계약은 그 계약을 공개한 경계 안에 육각형으로 그린다.
///
/// # Errors
/// 글을 쓰지 못하면 알린다. 메모리에 쓰므로 실제로는 일어나지 않는다.
pub fn render(structure: &Structure) -> Result<String, fmt::Error> {
    let ids = structure.boundaries().enumerate().map(|(number, (path, _))| (path, format!("b{number}"))).collect();
    let mut diagram = Diagram { structure, ids, text: format!("{LEGEND}flowchart TD\n"), others: BTreeMap::new() };
    diagram.boundary(structure.top(), 1)?;
    for (_, interface) in structure.boundaries() {
        for relation in &interface.relations {
            diagram.relation(relation)?;
        }
    }
    for (_, interface) in structure.boundaries() {
        for relation in interface.hidden_relations.iter().filter(|relation| !relation.is_nested()) {
            let [left, right] = relation.sides.each_ref().map(|side| diagram.side(side));
            writeln!(diagram.text, "  {} -.- {}", left?, right?)?;
        }
    }
    Ok(diagram.text)
}

struct Diagram<'a> {
    structure: &'a Structure,
    ids: BTreeMap<&'a ProjectPath, String>,
    text: String,
    /// 다른 저장소의 경계와, 그 경계를 그린 상자.
    others: BTreeMap<String, String>,
}

impl Diagram<'_> {
    /// 경계와 그 안의 것을 상자로 그린다.
    fn boundary(&mut self, path: &ProjectPath, depth: usize) -> fmt::Result {
        let indent = "  ".repeat(depth);
        let id = self.ids.get(path).cloned().unwrap_or_default();
        let place = self.structure.parent(path);
        let mut name = place.and_then(|above| path.relative_to(above)).unwrap_or(&path.to_string()).to_owned();
        let opened_to_all = place.and_then(|above| self.structure.interface(above)).is_some_and(|above| {
            above.relations.iter().any(|relation| relation.user == RelationUser::Everyone && relation.used == *path)
        });
        if opened_to_all {
            name.push_str(" *");
        }
        let children: Vec<ProjectPath> = self.structure.children(path).cloned().collect();
        let contracts: Vec<String> = self
            .structure
            .interface(path)
            .into_iter()
            .flat_map(|interface| &interface.public)
            .filter(|(_, public)| public.list == PublicList::Contracts)
            .map(|(file, _)| label(file.relative_to(path).unwrap_or(file.file_name())))
            .collect();
        if children.is_empty() && contracts.is_empty() {
            let (open, close) = if opened_to_all { ("([", "])") } else { ("[", "]") };
            return writeln!(self.text, "{indent}{id}{open}{}{close}", label(&name));
        }
        writeln!(self.text, "{indent}subgraph {id}[{}]", label(&name))?;
        for (number, contract) in contracts.iter().enumerate() {
            writeln!(self.text, "{indent}  {id}c{number}{{{{{contract}}}}}")?;
        }
        for child in &children {
            self.boundary(child, depth + 1)?;
        }
        writeln!(self.text, "{indent}end")
    }

    /// 관계 선언 하나를 선으로 그린다. 경계가 없거나 자리가 맞지 않는 선언은 문제로 따로 알리므로 그리지 않는다.
    fn relation(&mut self, relation: &Relation) -> fmt::Result {
        let (user, arrow) = match &relation.user {
            RelationUser::Everyone => return Ok(()),
            RelationUser::Boundary(user) => (user, "-->"),
            RelationUser::Subtree(user) => (user, "-- \"**\" -->"),
        };
        match (self.ids.get(user), self.ids.get(&relation.used)) {
            (Some(from), Some(to)) if !user.contains(&relation.used) && !relation.used.contains(user) => {
                writeln!(self.text, "  {from} {arrow} {to}")
            }
            _ => Ok(()),
        }
    }

    /// 숨은 관계의 한쪽을 가리키는 상자. 다른 저장소의 경계이면 상자를 새로 그린다.
    fn side(&mut self, side: &HiddenSide) -> Result<String, fmt::Error> {
        let name = match side {
            HiddenSide::Boundary(path) => match self.ids.get(path) {
                Some(id) => return Ok(id.clone()),
                None => path.to_string(),
            },
            HiddenSide::OtherRepository(name) => name.clone(),
        };
        if let Some(id) = self.others.get(&name) {
            return Ok(id.clone());
        }
        let id = format!("o{}", self.others.len());
        writeln!(self.text, "  {id}[/{}/]", label(&name))?;
        self.others.insert(name, id.clone());
        Ok(id)
    }
}

/// Mermaid의 이름표. 따옴표 안에서 뜻이 달라지는 글자를 바꿔 적는다.
fn label(text: &str) -> String {
    format!("\"{}\"", text.replace('#', "#35;").replace('"', "#quot;"))
}
