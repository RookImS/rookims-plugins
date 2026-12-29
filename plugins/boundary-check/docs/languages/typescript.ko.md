# TypeScript 참고서

이 문서는 디렉터리 경계 규칙을 TypeScript에 구현할 때 참고할 내용을 담는다. 함께 쓰는 JavaScript 파일도 다룬다. 모든 언어에 공통인 내용은 [언어별 참고서](README.ko.md)에 있다.

## 규칙과 맞는 정도

임포트가 파일을 가리키므로 파일 단위로 공개하는 규칙과 잘 맞고, 정리용 폴더도 문제없이 쓸 수 있다. 다만 언어가 막아 주는 것이 거의 없어 검사기가 대부분을 맡는다.

## 이름이 정의된 파일 찾기

`index.ts`, `export … from`, `export *`, 경로 별칭(`paths`)을 거치면 임포트 문에 적힌 파일과 이름이 정의된 파일이 다르다. 그래서 임포트 문만 읽지 않고, 컴파일러의 이름 해석으로 **파일에 나오는 모든 식별자**가 정의된 파일을 찾는다.

속성 이름까지 해석하면 임포트하지 않은 타입을 쓰는 것도 찾을 수 있다(3.4절). `shipping`이 `user`를 임포트하지 않고 `getBuyer().phoneNumber`를 쓰면, `phoneNumber`가 정의된 `user_profile.ts`의 사용으로 나온다. `type Buyer = UserProfile`처럼 다른 타입에 이름만 붙여 내보낸 것도 이렇게 찾는다. 이런 타입은 원래 타입과 함께 바뀌므로, 새로 정의한 타입으로 바꿔 내보낸 것이 아니다.

TypeScript 7.0에는 정식 API가 없고, 7.1(2026-12-17 배포)부터 `typescript/sync`와 `typescript/async`로 제공한다. 6까지 쓰던 `ts.createProgram`과는 쓰는 법이 다르다. 검사기는 프로젝트가 쓰는 TypeScript와 별도로 자기 버전을 고정한다.

```js
import { API, SymbolFlags } from "typescript/sync";
import { isIdentifier } from "typescript/ast/is";

const api = new API();
const [project] = api.createSnapshot({ openProjects: [tsconfigPath] }).getProjects();
const { program, checker } = project;

// 식별자가 정의된 파일을 찾는다. 다시 내보낸 이름이면 원래 정의까지 따라간다.
function definingFiles(identifier) {
  let symbol = checker.getSymbolAtLocation(identifier);
  if (symbol && symbol.flags & SymbolFlags.Alias) symbol = checker.getAliasedSymbol(symbol);
  return (symbol?.declarations ?? []).map((declaration) => declaration.path);
}

// 파일의 식별자를 모두 돌며 definingFiles를 부른다.
function visit(node) {
  if (isIdentifier(node)) console.log(node.text, definingFiles(node));
  node.forEachChild(visit);
}
for (const fileName of program.getSourceFileNames()) visit(program.getSourceFile(fileName));
api.close();
```

- `declaration.path`는 대소문자를 구분하지 않는 파일 시스템에서 소문자로 바뀌어 나온다. 파일 이름과 비교할 때 양쪽을 맞춘다.
- `getSourceFileNames()`에는 표준 라이브러리와 `node_modules`의 선언 파일도 들어 있으므로 프로젝트의 파일만 골라 돈다. 정의된 파일이 `node_modules`에 있으면 외부 라이브러리의 사용이다.
- JavaScript 파일은 `allowJs`를 켜야 `getSourceFileNames()`에 나온다. 켜지 않으면 알림 없이 검사에서 빠지고, 켜면 `require("…")`와 JSDoc에 적은 타입까지 같은 방법으로 해석된다.
- 저장소 안의 패키지를 이름으로 임포트하면 `package.json`이 가리키는 빌드 결과(`.d.ts`)가 정의된 파일로 나오고, 빌드하지 않았으면 찾지 못한다. 쓰는 쪽 `tsconfig.json`의 `references`에 그 패키지를 적어 두면 소스가 나온다. 이런 패키지가 심볼릭 링크로 연결되어 있으면(예: npm workspaces) 정의된 파일은 링크가 아니라 실제 경로로 나온다. 다만 `preserveSymlinks`를 켠 프로젝트에서는 `node_modules` 아래의 경로로 나와 외부 라이브러리로 보일 수 있으므로, 실제 경로로 바꿔 판정한다.

## 한 단위로 볼 파일

임포트 문 하나가 여러 파일을 함께 가리킬 때는 그 파일들을 한 단위로 보고, 인터페이스 파일에는 대표하는 파일만 적는다.

- **플랫폼마다 나눈 파일(예: React Native의 `TabBar.tsx`와 `TabBar.ios.tsx`):** 접미사가 없는 기본 파일을 적는다. 컴파일러는 그 가운데 하나만 찾는데, `moduleSuffixes`를 설정하지 않으면 기본 파일이고, 설정하면 적힌 순서에서 먼저 나오는 파일이다. 어느 쪽을 찾았든 기본 파일로 바꿔 판정하고, 공개 형태는 접미사가 붙은 파일에서도 뽑는다. 기본 파일이 없으면 접미사가 붙은 파일을 모두 적는다.
- **타입을 따로 선언한 JavaScript 파일(예: `fee.js`와 `fee.d.ts`):** `fee.js`를 적는다. 정의된 파일로 `fee.d.ts`가 나오므로 `fee.js`로 바꿔 판정한다.

`Button.module.css`나 `.json`처럼 따로 임포트하는 파일은 `Button.tsx`와 이름이 같아도 별개의 파일로 본다.

## 이름을 다시 내보내는 파일을 거치는 임포트

`index.ts`처럼 이름을 다시 내보내는 파일에서 가져와도, 판정할 때는 이름이 정의된 파일만 본다(3절). 그래서 다음 두 가지는 판정과 타입 검사를 통과하지만, 실행할 때 순환 때문에 `Cannot access … before initialization` 오류가 날 수 있다. 임포트 문이 가리키는 파일을 보고 따로 알린다.

- 하위가 상위의 파일에서 형제의 이름을 가져온다. 형제를 쓰는 관계가 선언되어 있으면 3.1절의 판정을 통과한다.
- 경계의 파일이 자기 경계의 `index.ts`에서 이름을 가져온다. 경계 안에 순환이 새로 생기면 보고한다(3.5절).

## 공개 형태 뽑기

`isolatedDeclarations`를 켜면 내보내는 함수와 변수에 타입을 적지 않은 곳이 오류가 된다. 이 상태에서 `tsc --declaration --emitDeclarationOnly`로 만든 선언 파일(`.d.ts`)이 그 파일의 공개 형태다. `isolatedDeclarations`는 `allowJs`와 함께 켤 수 없으므로, JavaScript 파일이 있으면 이름을 찾는 설정과 나눈다.

선례로 API Extractor가 있다. 패키지의 공개 형태를 `.api.md` 파일로 뽑아 저장소에 넣고, PR에서 달라진 줄을 검토하게 한다. 내보낸 API가 내보내지 않은 타입을 쓰면 `ae-forgotten-export`로 알리는데, 3.4절이 다루는 문제와 같은 종류다.

## 놓치기 쉬운 사용

| 방법 | 놓치는 이유 | 대응 |
|---|---|---|
| `declare global`로 선언한 타입, `declare module "…"`로 다른 파일의 타입에 덧붙인 선언 | 쓰는 파일에 선언한 파일의 임포트가 없다 | 식별자를 해석하면 선언한 파일이 나온다. 이미 있는 타입에 덧붙였으면 그 타입을 쓰는 모든 파일이 덧붙인 파일까지 쓰는 것으로 나오므로, 타입 이름은 덧붙인 선언을 빼고 판정한다 |
| `import type`, `import("…").Fee` 형태의 타입 | 실행할 코드에 남지 않아 도구에 따라 빠진다 | 식별자를 해석하면 함께 나온다. 규칙은 사용으로 본다(3절) |
| `declare module "…"`로 모듈의 타입을 통째로 선언하기(예: `*.vue`, 타입이 없는 라이브러리) | 실제 파일이나 라이브러리가 아니라 선언을 적은 파일이 정의된 파일로 나온다. 선언한 이름에 `*`가 없으면 실제 파일이 있어도 그렇다 | 임포트 문의 모듈 이름을 `program.getResolvedModuleFromModuleSpecifier`로 따로 해석해, 나온 파일이나 라이브러리로 판정한다. `*.vue`처럼 해석되지 않는 이름은 임포트한 파일의 위치에서 경로로 찾는다 |
| `import("…")`, `require("…")`로 불러오기 | 식별자가 아니라 문자열로 가리킨다. TypeScript 파일에서 `const fee = require("…")`로 가져오면 `fee`가 `any`라, 식별자를 해석해도 정의된 파일이 나오지 않는다 | 문자열이 그대로 적혀 있으면 파일로 바꾸고, 계산한 값이면 해석하지 못한 곳으로 알린다 |
| `any`, `as unknown as T` | 형태를 알 수 없어 정의된 파일을 찾지 못한다 | 공개 형태에 `any`가 있으면 위반으로 판정한다(3.4절) |
| 계약의 구현 | 형태만 맞으면 계약을 참조하지 않아도 넘길 수 있다 | 구현하는 파일이 `implements`나 `satisfies`로 계약 타입을 적게 한다(7절) |

## 언어와 도구에 맡길 수 있는 것

- 큰 경계를 패키지로 나누면, `package.json`의 `exports`에 적지 않은 경로는 패키지 이름으로 임포트할 수 없다. 저장소 안에서 상대 경로로 가져오는 것은 막지 못한다.
- 디렉터리마다 `composite`를 켠 `tsconfig.json`을 두면, `references`에 적지 않은 프로젝트의 소스를 임포트하거나 프로젝트 사이에 순환이 생길 때 오류가 난다. 참조한 프로젝트의 비공개 파일, 그 프로젝트가 다시 참조하는 프로젝트의 파일, 패키지 이름으로 임포트한 빌드 결과(`.d.ts`)는 막지 않는다.
- dependency-cruiser는 모듈 사이의 임포트를 경로 규칙으로 검사한다. 타입만 참조하는 임포트까지 보려면 `tsPreCompilationDeps`를 켠다.
- eslint-plugin-boundaries는 폴더를 요소로 보고 요소 사이의 임포트를 검사한다.

dependency-cruiser와 eslint-plugin-boundaries는 임포트를 기준으로 하므로, 다시 내보낸 이름을 정의된 파일까지 따라가는 검사는 따로 필요해 보인다.

## 테스트와 자동 생성 코드

테스트는 `*.test.ts`, `*.spec.ts`, `__tests__/`가 흔한 관례다. 프로젝트마다 다르므로 검사 설정에 적힌 경로를 따른다(2.4절).

## 확인한 방법

- **실행(TypeScript 7.0.2와 7.1.2, Node 24.18.0, 2026-12-25):** API로 정의된 파일 찾기(경로 별칭, `index.ts`, `export *`, `import type`, `declare global`, `declare module`, 임포트하지 않은 타입과 이름만 붙인 타입의 속성, JavaScript의 `require`와 JSDoc, 저장소 안의 패키지, 모듈의 타입을 통째로 선언한 `declare module`, TypeScript 파일의 `require`, 계산한 값으로 부르는 `require`와 `import`, 심볼릭 링크로 연결한 패키지와 `preserveSymlinks`), `index.ts`를 거친 순환의 실행 오류, `isolatedDeclarations`의 오류(TS9016)와 `allowJs`를 함께 켤 때의 오류(TS5053), `.d.ts` 뽑기, `exports`와 상대 경로, 프로젝트 참조가 막는 것과 막지 않는 것
- **실행(TypeScript 7.1.2, 2026-12-27):** 플랫폼마다 나눈 파일을 `moduleSuffixes`가 있을 때와 없을 때 어느 파일로 찾는지, `.js`와 `.d.ts`가 함께 있을 때 어느 파일로 찾는지
- **공식 문서:** 7.0과 7.1의 API 제공 여부, `tsPreCompilationDeps`, eslint-plugin-boundaries의 요소, API Extractor의 보고서와 `ae-forgotten-export`
- **확인하지 않음:** 7.1의 API가 앞으로 바뀔 수 있는지, 큰 저장소에서의 속도, dependency-cruiser와 eslint-plugin-boundaries가 다시 내보낸 이름을 따라가는지
