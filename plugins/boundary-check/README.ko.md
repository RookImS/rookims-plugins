# boundary-check

디렉터리마다 밖에 공개하는 파일과 서로 쓸 수 있는 관계를 적어 두고, 코드가 이를 지키는지 확인하는 Claude Code 플러그인이다. 지킬 규칙은 [디렉터리 경계 규칙](docs/directory-boundary-rules.ko.md)에 있다.

아직 만드는 중이라 마켓플레이스에서 설치할 수 없다. 저장소를 clone해 검사기를 직접 빌드하면, 명령으로 실행하거나 한 세션에서만 플러그인을 켜서([저장소의 개발 안내](../../docs/development.ko.md#고치면서-써-보기)) 써 볼 수 있다. 검사기가 직접 읽는 언어는 Python과 Rust이고, Claude가 작업하는 동안 검사기를 실행하는 훅은 아직 없다.

## 무엇을 하나
디렉터리에 인터페이스 파일 `_interface.toml`을 두면 그 디렉터리가 경계가 된다. 검사기는 인터페이스 파일과 검사 설정에 적은 구조를 읽어 다음 일을 한다.

- **선언을 확인한다.** 인터페이스 파일과 검사 설정의 형식이 맞는지, 적은 파일과 경계가 실제로 있는지, 경계 사이에 순환이 없는지 본다.
- **코드가 선언대로 쓰는지 확인한다.** 코드가 쓰는 파일과 외부 라이브러리, 공개 파일에 드러나는 타입, 소유하는 상태의 이름이 나오는 곳을 선언한 구조와 비교한다. Python과 Rust 코드는 검사기가 직접 읽는다. 직접 읽지 못하는 것은 아래의 '사용 목록'으로 받는다.
- **구조를 보여 준다.** 모든 인터페이스 파일에서 구조 기록과 구조도를 만든다. 파일을 고치기 전에 알아야 할 것과 읽을 인터페이스 파일, 쓸 수 있는 파일, 함수나 타입을 바꿀 때 영향을 받는 코드를 찾아볼 범위도 알려 준다.

플러그인을 켠 세션에서는 스킬이 구조를 설계하는 일과 이미 있는 코드에 규칙을 적용하는 일을 이끈다. 자세한 내용은 '스킬'에 있다.

## 적어 두는 파일
구조는 다음 세 파일에 적는다. 파일마다 무엇을 어떻게 적는지는 규칙 문서의 2.2~2.4절에 있다.

| 파일 | 두는 곳 | 담는 것 |
|---|---|---|
| 인터페이스 파일 `_interface.toml` | 경계로 만들 디렉터리마다 하나 | 경계가 맡은 일, 밖에 공개하는 파일, 하위 경계끼리 누가 누구를 쓸 수 있는지 |
| 검사 설정 `boundary-check.toml` | 프로젝트 디렉터리에 하나 | 최상위 경계로 볼 디렉터리, 그 밖에 있는 파일이 속하는 경계, 테스트와 실험용 코드의 경로, 고치지 못한 위반 |
| 구조 기록 `_structure.toml` | 최상위 경계의 디렉터리에 하나 | 모든 인터페이스 파일에서 뽑은 역할, 상태, 전용 라이브러리. 검사기가 만들며 손으로 고치지 않는다 |

구조를 정하는 것은 인터페이스 파일이다. 주문을 맡은 경계라면 다음과 같이 적는다.

```toml
# app/order/_interface.toml
role = "주문을 받아 결제, 배송, 환불까지 처리한다"
hides = "결제와 배송을 어떤 순서로 진행하는지"

[public]
"order_service.py" = "주문 생성과 조회"

[republished]
"payment/payment_result.py" = "order_service가 이 타입을 반환한다"

[relations]
"refund -> payment" = "환불하는 도중에 결제를 취소한다"
```

- `role`에는 경계가 맡은 일을, `hides`에는 바뀌어도 밖의 코드는 그대로여야 하는 결정을 적는다.
- `[public]`에는 경계 밖에서 쓸 수 있는 파일을 적는다. 적지 않은 파일은 경계 안에서만 쓴다. 프레임워크가 부르는 진입점, 구현을 넘겨받는 계약, 아직 구현하지 않은 파일은 `[public.entry_points]`처럼 그 안의 목록에 나눠 적는다.
- `[republished]`에는 하위 경계가 공개한 파일 가운데 이 경계 밖에도 여는 것을 적는다.
- `[relations]`에는 하위 경계끼리 누가 누구를 쓸 수 있는지를 적는다. 위의 예에서는 `refund`가 `payment`의 공개 파일을 쓸 수 있다.

소유하는 상태나 전용 라이브러리처럼 그 밖에 적을 수 있는 것은 규칙 문서의 2.2절에 있다.

## 문서
| 문서 | 담는 것 |
|---|---|
| [디렉터리 경계 규칙](docs/directory-boundary-rules.ko.md) | 경계를 나누고, 쓰고, 바꿀 때 지킬 규칙 |
| [규칙마다 누가 확인할지](docs/who-checks.ko.md) | 규칙마다 확인할 것을 검사기, 훅, 스킬, Claude, 사용자 가운데 누가 맡고 어떻게 대응하는지. 이 플러그인을 만들 때의 기준이다 |
| [언어별 참고서](docs/languages/README.ko.md) | 언어마다 코드를 읽는 방법과, 규칙과 부딪히는 곳 |
| [개발 안내](docs/development.ko.md) | 이 플러그인을 고치거나 다른 언어의 분석을 더할 때 따를 것 |
| [구현 현황](docs/implementation-status.ko.md) | 규칙마다 지금 구현한 것과 남은 것 |
| [구현 기록](docs/implementation-record.ko.md) | 규칙을 어떻게 검토했고 무엇을 고려해 설계했는지 |

## 검사기 빌드하기
[Rust](https://rustup.rs) 1.101 이상이 필요하다. 저장소를 clone한 디렉터리에서 다음을 실행하면 `plugins/boundary-check/checker/target/release/boundary-check`가 만들어진다.

```
cd plugins/boundary-check/checker
cargo build --release
```

아래의 명령은 이 실행 파일이 `PATH`에 있을 때를 기준으로 적었다. 검사할 프로젝트가 git 저장소 안에 있으면 git도 필요하다. 어떤 파일을 관리하는지 git에 물어, 그 파일을 빠짐없이 검사하기 때문이다.

## 프로젝트에 적용하기
플러그인을 켠 세션에서는 이 일을 아래의 '스킬'에 맡길 수 있다. 직접 하려면 다음과 같이 한다.

1. 프로젝트 디렉터리에 검사 설정 `boundary-check.toml`을 만들고, `top = "app"`처럼 최상위 경계로 볼 디렉터리를 적는다. 나머지는 규칙 문서의 2.4절에 있다.
2. 규칙 문서의 6.2절과 9.1절에 따라 구조를 정하고, 경계로 만들 디렉터리마다 인터페이스 파일을 둔다. 하나도 두지 않으면 최상위 경계로 적은 디렉터리 전체가 경계 하나다.
3. `boundary-check record --write`로 구조 기록을 만든다.
4. `boundary-check check`로 선언과 코드를 확인한다. 구조를 정하는 동안에는 `--declarations-only`를 붙여 선언만 확인할 수 있다.

## 스킬
플러그인을 켠 세션에서는 Claude가 필요한 때에 다음 스킬을 불러 쓴다. `/boundary-check:design`처럼 직접 불러도 된다. 두 스킬 모두 검사기의 명령을 실행하므로 `boundary-check`가 `PATH`에 있어야 한다.

| 스킬 | 쓰는 때 | 하는 일 |
|---|---|---|
| `design` | 새 구조를 설계하거나, 경계나 관계, 계약을 바꿀 때 | 나누는 기준이 다른 구조를 비교해 하나를 고르고, 초안을 프로젝트 밖에서 만들어 검사한 뒤 승인을 요청한다. 승인받으면 초안을 프로젝트에 옮기고 구조 기록을 만든다 |
| `adopt` | 이미 있는 코드에 규칙을 처음 적용하거나, 적용하던 일을 이어서 할 때 | 어느 코드가 어느 코드를 쓰는지 세어, 나눌 구조와 만들 차례를 정하고 승인을 요청한다. 승인받으면 여러 곳이 함께 쓰는 코드부터 하나씩 경계로 만들며 위반을 고친다. 지금 고치지 못하는 위반은 승인받아 목록에 적는다. 나눌 계획은 검사 설정에 적어, 도중에 멈춰도 이어서 할 수 있다 |

승인을 요청할 때는 권하는 구조와 그 까닭, 경계를 그린 트리와 경계 사이의 관계, 다른 구조와 비교한 표, 다르게 정할 수도 있던 것, 짐작했거나 남겨 둔 것을 보여 준다. 승인받기 전에는 프로젝트의 인터페이스 파일과 검사 설정을 고치지 않는다.

## 명령
| 명령 | 하는 일 |
|---|---|
| `boundary-check check` | 선언과 코드에서 규칙에 어긋난 곳을 찾는다. 검사기가 직접 읽지 못하는 코드는 `--uses 파일`로 사용 목록을 넘기면(`-`는 표준 입력) 함께 판정한다. `--declarations-only`를 붙이면 선언만 확인한다 |
| `boundary-check record` | 구조 기록을 만들어 출력한다. `--write`를 붙이면 파일로 저장한다 |
| `boundary-check diagram` | 구조도를 Mermaid 형식으로 출력한다 |
| `boundary-check usable 파일` | 그 파일을 고치기 전에 알아야 할 것(예: 직접 고치지 않는 코드이면 무엇에서 만드는지, 숨은 관계가 있으면 함께 확인할 경계)과 읽을 인터페이스 파일, 그 파일이 쓸 수 있는 다른 경계의 파일을 보여 준다 |
| `boundary-check scope 파일` | 그 파일의 함수나 타입을 바꿀 때 영향을 받는 코드를 찾아볼 범위를 보여 준다 |

- 검사 설정은 명령을 실행한 디렉터리부터 위로 올라가며 찾는다. 다른 곳의 프로젝트를 볼 때는 `--project 디렉터리`를 붙인다.
- `usable`과 `scope`에 넘기는 파일은 절대 경로나, 프로젝트 디렉터리를 기준으로 한 경로로 적는다. `usable`에는 아직 만들지 않은 파일의 경로도 넘길 수 있고, 그 자리에 만들면 속할 경계를 기준으로 답한다. 두 명령 모두, 프로젝트 안에 있어도 프로젝트의 일부로 보지 않는 디렉터리(예: 설치한 라이브러리, 같은 저장소의 다른 worktree)의 파일에는 답하지 않고, 프로젝트의 파일이 아니라고 알린다.
- `--format json`을 붙이면 다른 프로그램이 읽을 수 있게 JSON으로 출력한다.
- 테스트와 실험용 코드는 선언하지 않은 파일도 쓸 수 있으므로, `usable`은 쓸 수 있는 파일의 목록 대신 무엇을 쓸 수 있는지를 알린다. 그런 코드이거나 어느 경계에도 속하지 않는 파일이면 JSON의 `files`는 `null`이다.
- 읽을 수 없는 인터페이스 파일이 있으면, `check`가 아닌 명령은 그 파일만 알리고 끝난다. 구조를 다 알지 못한 채로 답하면 틀린 답이 맞는 것처럼 보이기 때문이다.

`check`는 찾은 것마다 파일과 줄, 규칙 문서의 절, 까닭, 푸는 방법을 알린다.

```
violation  app/order/order_service.py:4  uses_test (rule 3.7)
  Uses `sample_order` in `tests/order/samples.py`, which is test code.
  Fix: Move the code that is not only for tests out of the test file.
```

찾은 것은 세 가지로 나뉜다. 여러 가지를 함께 찾으면 표에서 가장 위에 있는 것의 종료 코드로 끝난다.

| 찾은 것 | 뜻 | 종료 코드 |
|---|---|---|
| `violation` | 규칙에 어긋나 고쳐야 한다 | 1 |
| `unjudged` | 검사기가 판정하지 못해, 규칙 문서를 보고 직접 판단해야 한다. 읽지 않은 코드 파일이 있을 때도, 그 파일이 무엇을 쓰는지 모르므로 여기에 해당한다 | 3 |
| `notice` | 어긋나지는 않았지만 살펴볼 것이다. 어느 파일에도 맞지 않는 패턴처럼 잘못 적었을 수 있는 것이 그 예다 | 0 |

찾은 것이 없으면 0으로 끝난다. 검사 설정이 없거나 읽을 수 없을 때, git 저장소인데 git에 물을 수 없을 때, 명령을 잘못 적었을 때처럼 명령을 실행하지 못했으면 2로 끝난다.

## 사용 목록
코드가 실제로 쓰는 것을 적은 JSON이다. 검사기가 직접 읽지 못하는 코드를 판정하려면, 이 목록을 만들어 `check --uses`로 넘긴다. 검사기는 직접 읽은 것에 이 목록을 더해 판정하므로, 직접 읽을 수 있는 것은 적지 않아도 된다. 언어마다 무엇을 직접 읽는지는 [언어별 참고서](docs/languages/README.ko.md)의 그 언어 문서에 있다. TypeScript 코드라면 다음과 같이 적는다.

```json
{
  "version": 2,
  "read_files": ["app/order/order_service.ts", "app/order/payment/gateway/gateway_client.ts"],
  "uses": [
    {"user": "app/order/order_service.ts", "line": 4, "used": "app/order/payment/fee_calculator.ts",
     "item": {"name": "calcFee", "hidden": false}}
  ],
  "mentioned_files": [
    {"file": "app/order/order_service.ts", "line": 9, "mentioned": "app/order/shipping/shipping_service.ts"}
  ],
  "libraries": [
    {"user": "app/order/payment/gateway/gateway_client.ts", "line": 1, "library": "acme-pay"}
  ],
  "exposed_types": [
    {"file": "app/order/order_service.ts", "line": 12, "name": "placeOrder",
     "defined": {"file": {"path": "app/order/payment/payment_result.ts", "hidden": false}}, "raised": false}
  ],
  "states": [
    {"file": "app/order/order_service.ts", "line": 16, "state": "table: orders"}
  ],
  "unresolved": [
    {"file": "app/order/order_service.ts", "line": 20, "reason": "the module name is built at run time"}
  ]
}
```

각 필드에 무엇을 적는지는 [`uses.rs`](checker/src/actual_uses/use_list/uses.rs)에 있다. 목록에 없는 것은 쓰지 않는 것으로 보므로, 목록을 만들 때는 다음을 지킨다.

- 경계에 속한 코드 파일 가운데 검사기가 직접 읽지 못하는 것을 모두 읽고 `read_files`에 적는다. 빠진 파일이 있으면 검사기가 판정하지 못했다고 알린다.
- 읽은 파일에서 무엇을 쓰는지 알아내지 못한 곳과 읽지 못한 파일은, 까닭과 함께 반드시 `unresolved`에 적는다.
- 다른 파일을 정말 쓰는지 알 수 없는 곳은 `mentioned_files`에 적는다. 파일의 이름을 문자열로 적었지만 그 문자열로 파일을 불러오는지 알 수 없는 곳(예: 프레임워크의 함수에 넘긴 이름)과, 설명에 적은 예시 코드처럼 실행하는지 알 수 없는 코드가 쓰는 곳이 해당한다. 예시 코드는 실행한다면 테스트이므로, 아래의 `"user_is_test": true`도 적는다. 검사기는 그 파일을 쓴다고 보았을 때 규칙에 어긋나는 곳만, 정말 쓰는지 확인하라고 알린다.
- 구현 파일 안에 함께 적은 테스트(예: Rust의 `#[cfg(test)]`)가 쓰거나 이름을 적은 것이면, `uses`와 `mentioned_files`의 그 항목에 `"user_is_test": true`를 더 적는다. 그런 테스트에 정의된 것을 쓰는 곳이면 `uses`의 항목에 `"used_is_test": true`도 적는다. 적지 않으면 일반 코드로 보고 판정한다.
- 공개 파일에서 인자나 반환값의 타입을 적지 않은 함수는, `exposed_types`에 `"defined": "not_written"`으로 적는다. 빠뜨리면 드러나는 타입이 없는 함수로 보고 통과시킨다.
- `states`에는 인터페이스 파일에 소유한다고 적은 상태의 이름이 코드의 어디에 나오는지 적는다. 찾을 이름은 구조 기록에 모여 있다.

## 개발
이 플러그인을 고칠 때는 [개발 안내](docs/development.ko.md)를 따른다. 이 플러그인의 코드도 같은 규칙에 따라 경계로 나눴고, 규칙을 지키는지는 테스트가 확인한다.
