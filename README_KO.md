# policy-kernel

Core 평가를 통과하려면 adequacy 정책이 필요하다. 빈 정책은
`PK-ADEQ-POLICY-EMPTY` 사유를 내며, 소비자 profile schema 3/4는 실행 전에
거부한다. Negative ID는 `changed_behavior_ids`에도 포함하고 실행된 test ID에
매핑해야 한다. Frozen profile의 파싱은 유지하지만 빈 placeholder로 준비 완료를
입증할 수 없다. [Adequacy 계약과 호환성 변경](docs/integrations/adequacy.md)을 참조한다.

[npm workspace 공유 lock 확장](docs/integrations/npm-workspaces.md)은 schema 4 /
selection 3의 단일 root graph에 명시적 member를 추가합니다. Root audit 한 번으로
root와 member를 감사하며 member별 lock은 만들지 않습니다. Node 26.12.0/npm 11.20.0
네이티브 fixture 결과는 **로컬 범위 충족(local scope satisfied)** 이며 TJERP 도입 완료나
Trusted 증거가 아닙니다. [현재 상태](docs/status.md)를 참고하세요.

Root npm override는 graph의 `workspace.overrides`와 `package.json.overrides`에 동일한 검토된
객체를 선언하여 사용합니다. 정확한 stable 버전과 package scope 한 단계만
지원하며 contract 대상, member override, 적용되지 않는 규칙과 lock 불일치는
거부합니다. 고정 toolchain의 네이티브 fixture는 취약/수정 override 버전을 단일
root audit으로 검증합니다. [제한과 검증 명령](docs/integrations/npm-workspaces.md#reviewed-root-overrides)을 참고하세요.

서드파티 `bundleDependencies`는 lock의 부모 package에 HTTPS npm registry tarball과
sha512 integrity가 있어야 허용합니다. Audit configuration은 각 항목을
`bundled, not individually audited`로 기록하며, 호스트에 설치되지 않은 optional
플랫폼 부모도 포함합니다. Root/member bundle은 계속 거부합니다.
[Bundle 계약](docs/integrations/npm-workspaces.md#third-party-bundled-dependencies)을 참고하세요.

증거(evidence)를 릴리스 정책과 대조해 결정하는 결정론적 Rust 구성 요소 모음입니다.
이 커널은 에이전트 실행 환경이나 모델 제공자에 의존하지 않습니다. 타입이 정해진 입력을
평가해 타입이 정해진 결정을 만들고, 인증과 릴리스 권한은 명시적인 통합 경계에서만
다룹니다.

[English README](README.md)

## 제공하는 기능

- 버전이 관리되는 정책·증거·신원·결정 계약과 JSON Schema
- `policy-core`의 결정론적 병합 전·병합 후 정책 평가
- 로컬 자문용 CLI와 GitHub Actions 권한 평가 경계인 `policy-ci`
- 제한된 증거 수집, 프로젝트 프로필 검증, 보고서 정규화, 트랜잭션 bootstrap 설치기
- React/TypeScript, .NET, 풀스택 소비 프로젝트를 위한 Rust 기반 인수 검증 fixture

`ReadyToMerge`는 제공된 증거에 대한 평가 결과일 뿐, 배포 권한이 아닙니다. 릴리스에는
인증된 CI 관측값, 정확히 같은 HEAD의 필수 검사, 보호 브랜치 병합 증거, 소유자 승인이
추가로 필요합니다. 릴리스 용도로 결과를 사용하기 전
[신뢰 모델](docs/trust-model.md)을 읽어야 합니다.

## 현재 상태와 범위

[범위 결정(Task 18)](docs/tasks/task-18/README.md)은 제품을 결정론적
evidence·scope·release 판정으로 좁힙니다. 새로운 exact native 도구 조합과
bootstrap preset 추가는 중단했습니다. [Native 계약](docs/integrations/native-contracts-v1.md)은
v1 타입, adapter 측 원본·subject importer와 kernel 소유 로컬 scope verifier를 제공합니다. 기존 profile·CLI 경로·bootstrap 복구와 필수 환경 검사는
유지하고, TJERP 실행은 변경하지 않습니다.

독립형 [debt ratchet v1](docs/integrations/debt-ratchet-v1.md)은 승인된 기준선과
제안된 허용량을 실제 관측 개수와 비교하여 증가와 문맥 교체를 거부합니다.
언어 분석은 생산자가 담당하며, 이 판정은 실행 신뢰를 부여하거나 scope·merge
gate를 충족하지 않습니다.

계획 PR 8로 stage 1 구현을 완료했습니다. TJERP main `3c62b9e`의
`tools/policy-adoption`이 harness를 소유하며 공개 HTTPS로 policy-kernel
`4df10fa`를 고정합니다. 이 저장소의 제품 module·example·catalog 시험은 제거했고,
고정된 실행 경로는 영향을 받지 않습니다. [소유권 안내](docs/integrations/tjerp-adoption.md)에서
도입 기록을 확인할 수 있습니다. 합성 [split-consumer fixture](examples/split-consumer/README.md)는
report·audit·version 회귀 검증을 유지합니다.
`cargo test --locked --offline -p policy-acceptance --test native_split_consumer`는
staging을 검증하며 native 실행은 명시적으로 선택해야 합니다. 증거는 로컬 advisory이며
stage 1 구현 완료가 promotion이나 protected merge를 의미하지 않습니다.
Frontend는 Vite 6.4.5 / Vitest 4.1.12와 source-map-js 1.2.2를 고정합니다.
Split-consumer lock 갱신 내용은
[감사 기록](docs/integrations/native-fixture-audit.md#split-consumer-follow-up)에 정리했습니다.

네이티브 프리셋 acceptance는 Vite 7.3.7 / Vitest 4.1.12를 고정한 bootstrap 1.1.1을 선택하며,
1.1.0 asset의 바이트는 그대로 유지합니다. Fixture는 영향을 받는 의존성 경로에만
minimatch 11.0.10 override를 적용합니다. 관리 Jest runner·CI 보증은
종료했으며 Rust JSON reader와 wire enum은 호환용으로 유지합니다. 동결 bootstrap
바이트와 receipt 복구·제거를 보존하며 schema는 바꾸지 않습니다.
[현재 상태](docs/status.md#jest-transition-managed-execution-ended)를 참고하세요.

[대체 Vitest fixture](examples/react-vitest/project-profile.json)는 Node 22.19.0/npm 10.9.4,
`web/` 아래 React SSR, 실제 skip 및 중첩 `omit=dev` 감사 회귀를 추가합니다.
일반 프로필 시험은 Vitest로 옮기며 프로필만 남긴 Jest corpus로 호환성을 검사합니다.
Vitest JSON에는 retry 이력이 없으므로 `retry: 0` 설정만으로 Jest의 재시도 뒤 성공 거절과
동등한 보장을 제공하지 않습니다.
[실행 명령과 한계](docs/integrations/acceptance.md#alternate-vitest-transition)를 참고하세요.

이 워크스페이스에는 Task 1–14의 구성요소가 구현되어 있습니다. 근거와 남은 구현·통합·운영 조건은
[현재 상태](docs/status.md)와 [Task 색인](docs/tasks/README.md)에서 확인할 수 있습니다.
[Task 15](docs/tasks/task-15/README.md)는 호환 도구·버전 선택, 실행 독립성,
의존성·knowledge 증거의 누락 및 인증된 소비 프로젝트 통합을 추적합니다.
완료된 수정과 남은 작업은 해당 Task 랜딩 페이지와 현재 상태 문서에서 확인하세요.
15.10까지의 로컬 구현·검증은 완료했습니다. 게시된 후보 `751fa76`은 실제 GitHub에서
Release 검증, Rust 1.85/1.95 × Ubuntu/macOS 매트릭스와 네 가지 네이티브 소비 조합을
통과했습니다. 근거는 [원격 실행 기록](docs/archive/reviews/2026-09-16-task-15-hosted-verification.md)에
있습니다. 같은 후보의 원격 mutation은 당시 정책에서 통과했습니다(448개 검출,
13개 실행 불가, 미검출·시간 초과 0개). 이 결과는 채택한 모든 변형의 빌드와 검출을
요구하는 강화된 정책에서는 실패합니다. 정확한 생성·대체 계약과 이후 로컬 실행은
[mutation 후속 기록](docs/archive/reviews/2026-09-21-task-15-strict-mutation.md)에
구분해 기록합니다. 새 로컬 전체 실행에서는 원본 선택 449개와 대체 변형 12개를 모두
검출했고, 실행 불가·미검출·시간 초과는 0개이며 baseline 5회가 성공했습니다.
교체한 원래 생성식 12개 자체를 검출 성공으로 집계하지 않습니다. 측정 당시 dirty였던
변경은 이후 `1d48a92`로 커밋됐고 `c79571e`에서 원격 main에 반영됐습니다.
새 원격 검증 결과는 여기에 기록하지 않았습니다.
15.11의 운영 증거와 소유자 승인은 남아 있습니다.
이것이 운영 환경 프로모션 완료를 뜻하지는 않습니다. [프로모션 프로토콜](docs/promotion.md)에
정의된 실제 shadow 기간, 보호 브랜치 병합 증거, 독립 제공자 검토는 별도로 충족해야 합니다.

2026-09-30 [코드베이스 리뷰 보완](docs/archive/reviews/2026-09-30-codebase-review-remediation.md)은
커널 판정을 강화합니다. 센서 not-applicable 예외는 변경된 모든 경로를 덮어야 하고,
모든 조치 대상 finding이 유효하게 waiver된 blocked 리뷰는 승인 리뷰와 충돌로 보지 않으며,
사유 없이 준비 상태를 보류한 gate가 준비 상태를 유지할 수 없습니다. controller 서명 바이트는
명시적 canonical JSON에서 만듭니다. 이 기록은 로컬 검증만 담고 있으며 원격 결과나 프로모션을
주장하지 않습니다. 후속 [미검토 영역 리뷰](docs/archive/reviews/2026-09-30-remaining-area-review.md)는
bootstrap이 설치하는 파일이 umask를 따르도록 하고 엄격 mutation 검사 범위를 센서 판정까지 넓혔으며,
이 역시 로컬 검증만 기록합니다. [설계 결정 변경](docs/archive/reviews/2026-09-30-design-decisions.md)은
configuration 바인딩이 checkout 위치에 좌우되지 않게 하고, authoritative 판정에서 execution·adequacy
증거의 head 바인딩을 요구하며, merge 보호 여부를 GitHub 브랜치 관측과 대조하고, 경로 glob의 `*`가
한 경로 단계 안에서만 매칭되게 합니다(디렉터리를 넘으려면 `**`를 씁니다).

센서와 knowledge 경로 필터는 [GitHub 호환 부분집합](docs/trust-model.md)만 허용합니다:
ASCII 영숫자와 `.`, `_`, `-`, `/`, 한 경로 단계의 `*`, 단계 전체를 차지하는 `**`입니다.
그 밖의 문법은 fail-closed로 거부합니다. `src/*.jsx?` 대신 `src/*.js`와 `src/*.jsx`를
별도 항목으로 사용해야 하며, 부정 패턴과 순서에 따른 제외는 지원하지 않습니다.

프로젝트는 Rust 우선 정책을 따릅니다. 저장소의 실행 로직, CLI, 검증 도구, 보고서 변환,
bootstrap 설치기, 테스트는 Rust로 작성합니다. JavaScript/TypeScript, Svelte, C#은 `examples/`
아래에서 승인된 네이티브 소비 프로젝트 fixture 및 선언형 도구 설정에만 사용합니다.

## 요구 사항

Schema 3 소비자는 검토한 NuGet 프로젝트에
[P2 생성 파일 계약](docs/integrations/consumer-schema3.md#compiler-generated-files-p2)을
명시적으로 적용할 수 있습니다. `EmitCompilerGeneratedFiles=true`와 프로젝트 기준
`obj/generated` 조합만 허용하며 명령, 상속 및 symlink를 검사합니다. 로컬 검증은
advisory이며 증거를 Trusted로 승격하지 않습니다.

프런트엔드 프로젝트는 [프로젝트 소유 도구 버전](docs/integrations/tool-selection.md#project-owned-frontend-versions-schema-4) 경로를 선택할 수 있습니다. 프로필 schema 4 / selection schema 3은 버전 수용 규칙과 Vitest·Playwright·process·npm 감사 및 호환 전용 Jest 계약을 분리합니다. 설치 버전 선택은 선택 사항이지만 실제 도구 관측과 선언한 runtime·lock 검사는 필수입니다. `migrate-profile FILE --target-schema 4`는 원본을 바꾸지 않고 후보를 출력합니다. 사용자 프로필 전용 bootstrap 1.3.0은 `frontend` 또는 `react-typescript` 이름의 이 프로필을 받고 네이티브 파일을 사용자 소유로 둡니다. [native 적합성 안내](docs/integrations/acceptance.md#project-owned-frontend-conformance)에는 소비자 후보 입력과 원본 보고서 보존 절차가 있습니다. 검증 범위와 특정 커밋의 hosted 실행 결과는 [Task 17](docs/tasks/task-17/README.md)에 기록하며, 운영 승격은 별도입니다.

네이티브 적합성 검사는 schema 2 Vitest 프로필을 schema 4로 변환한 뒤 record 수용 규칙과
provisioning 없는 설정으로 실행하며, 모든 센서의 통과를 요구합니다.

Svelte·SvelteKit 프로젝트용 preset은 없습니다. [Svelte 도입 안내](docs/integrations/svelte.md)는
native 계약 또는 프로젝트 소유 schema 4 프로필이라는 두 지원 경로를 설명하며,
[예제 소비 프로젝트](examples/svelte-kit/README.md)가 두 경로를 모두 실행합니다.

호환성 실행기의 [schema 3 소비 프로필](docs/integrations/consumer-schema3.md)은 선택된
.NET 11 RC1/VSTest 17.14.1 및 Playwright 1.63.0 조합, 프레임워크 설정 상속,
통합 테스트 프로젝트를 지원합니다. Schema 3에는 사용자 프로필 전용 bootstrap
1.2.0을 사용하며 기존 1.1.0 프리셋은 유지합니다. 로컬 검증 근거와 남은 적용 조건은
[Task 16](docs/tasks/task-16/README.md)에 기록합니다.

- 소스 빌드에는 Rust **1.85.0** 이상을 요구합니다.
  [rust-toolchain.toml](rust-toolchain.toml)은 재현 가능한 개발 및 릴리스 검증의
  기본값으로 `rustfmt`, `clippy`를 포함한 **1.95.0**을 유지합니다. 자세한 내용은
  [Rust 및 의존성 호환성](docs/integrations/rust-compatibility.md)을 참고하세요.
- 검증한 `policy-cli`, collector, project-verification, bootstrap 바이너리
  실행 경로에는 Rust나 에이전트 프레임워크 설치가 필요하지 않습니다.
  호환 OS·시스템 런타임과 호출자가 선택한 외부 도구는 필요합니다.
  `xtask check-residue` 같은 저장소 검증 명령은 Cargo와 선택된 Rust 도구가 필요합니다.
- CI 어댑터와 소비 프로젝트 인수 검증에 필요한 Git
- 네이티브 도구는 채택된 [선택 계약](docs/integrations/tool-selection.md)을 따릅니다.
  내장 프로필의 설치 선택은 Node 22.18.0 / npm 10.9.3 및 .NET SDK 9.0.304이며,
  추가 React/Vitest SSR 소비 조합은 Node 22.19.0 / npm 10.9.4를 선택합니다.
  요청 호환 범위, 정확한 설치 선택, 실제 관측 버전은 각각 기록합니다.
- 인증 컨트롤러와 암호 검증 테스트에는 OpenSSL이 필요합니다. 소유자가 관리할 신뢰 기준은
  [컨트롤러 참조 구현](action/controller.md)을 참고하세요.

## 시작하기

저장소를 받은 뒤, 잠긴(lockfile 고정) 워크스페이스를 빌드하고 테스트합니다.

```console
cargo fetch --locked
cargo build --locked --workspace
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
```

manifest는 검토된 호환 의존성 범위를 사용하고, 체크인된 `Cargo.lock`은 정확히 테스트된
해결 결과를 기록합니다. 재현 가능한 빌드와 검증에는 `--locked`를 사용하세요. 새로 해결
가능해진 호환 버전이 자동으로 테스트된 버전이 되는 것은 아닙니다.

엄격한 Clippy 검사는 워크스페이스 lint 설정과 `clippy.toml`을 사용해 함수 인자 5개,
bool 인자 2개를 초과하면 실패합니다. `cargo run --locked -p xtask -- check-residue`는
내부 크레이트 의존 방향의 명시적 허용 목록을 적용하고, 워크스페이스 멤버 밖의 path
의존성을 거부하며, 기존 런타임 검사를 실행합니다. 의존성 위반은 정렬된 순서로 한 번에
보고합니다.
측정 기준선, 허용된 간선, 실패 동작은
[구조 검증 게이트](docs/integrations/structure-gates.md)를 참고하세요.

path 멤버 검사에는 Cargo patch나 설정으로 추가된 해석 그래프의 로컬 패키지도
포함됩니다. 테스트와 잔여물 검사가 전체 그래프를 오프라인으로 읽을 수 있도록
`cargo fetch --locked`로 모든 플랫폼의 의존성을 먼저 캐시합니다.

### 로컬 자문 평가 실행

`policy-cli evaluate-pre`와 `inspect`는 JSON 파일 또는 표준 입력(`-`)을 읽습니다.
병합 전 평가는 항상 자문 모드로 수행합니다.

```console
cargo run --locked -p policy-cli -- evaluate-pre tests/fixtures/pre-merge/ready.json
cargo run --locked -p policy-cli -- inspect tests/fixtures/evidence/valid.json
cat decision.json | cargo run --locked -p policy-cli -- inspect -
```

`evaluate-pre`의 종료 코드는 `ReadyToMerge`이면 0, `Blocked`이면 2,
`Inconclusive`이면 3, 잘못된 입력이면 64입니다. `inspect`는 타입이 정해진 병합 전/후
결정 또는 증거 묶음을 검증해 출력하지만, 제공된 결정을 재계산하거나 인증하지는 않습니다.

`evaluate-scope --expected FILE --observations FILE`은 native 로컬 scope를 평가합니다.
v0.1.4부터 [프로세스 검사 요구사항](docs/integrations/native-contracts-v1.md#process-check-requirements)을
단독으로 또는 테스트 스위트에 연결된 요구사항과 함께 사용할 수 있습니다.
`evaluate-ratchet --rule FILE --observation FILE`은 기존 ratchet 검증기로
승인된 baseline·head baseline과 관측된 부채 개수를 비교합니다.

```console
cargo run --locked -p policy-cli -- evaluate-ratchet --rule rule.json --observation observation.json
```

두 명령 모두 통과는 0, 비통과는 2, 잘못된 입력은 64로 종료합니다.
`evaluate-ratchet`은 결정론적인 `RatchetResultV1` JSON 객체 하나를 출력하며,
파싱 또는 구조 검증에 실패한 JSON 입력도 위반 사유를 포함해 출력합니다.
파일 누락이나 잘못된 명령 인수는 stderr 진단만 출력하며 JSON 결과는 없습니다.
한 입력에는 표준 입력(`-`)을 사용할 수 있지만 두 입력에 동시에 사용할 수는 없습니다.
자세한 내용은 [ratchet 입력·결과 계약](docs/integrations/debt-ratchet-v1.md#cli)을 참고하세요.

### PR 증거 평가

```console
policy-cli gate --repo owner/repo --pr 42 --policy .policy-kernel/gate.json --output gate-42.json
```

Unix에서 자문 gate는 호출자가 인증한 `gh`를 사용합니다. PR의 대상 브랜치 최신 커밋에서 정책을 읽고,
v5 정책의 라벨과 변경 경로 규칙으로 검사 범위를 결정합니다.
여러 native 검사가 CI 작업과 아티팩트 하나를 공유할 수 있습니다. gate는 선택된
검사와 아티팩트에 관측이 있는 그룹 내 검사를 검증합니다.
네이티브 CI 검사는 명령과 설정을 PR의 base SHA, head SHA 또는 GitHub 트리에서 다시 계산한
소스 인벤토리에 바인딩할 수 있습니다.
대상 브랜치 정책이 허용하면 `--local-attestation`으로 서명된 로컬 실행도 검증합니다.
대상 브랜치의 서명자 레지스트리에서 빈 줄과 주석을 제외한 모든 줄을 해석할 수 있어야 합니다.
잘못된 항목이 있으면 `unknown` 판정에 해당 줄 번호를 표시합니다.
서명된 범위는 같은 승인 요구사항 파일을 사용하고 로컬 증거로
평가할 각 검사의 native 규칙과 바인딩을 포함해야 합니다. 문맥 바인딩은
출처 이름이 들어 있는 틀을 승인하고, gate는 서명된 값이 현재 PR과 일치하는지 확인합니다.
로컬 대상으로 등록된 native 검사는 서명할 로컬 범위에 `source.local_bindings`를 지정할 수 있으며,
CI는 `source.bindings`를 사용합니다.
서명할 때와 gate에서 평가할 때의 검증기 버전이 같아야 합니다.
버전을 올리면 다시 서명하세요.
`ready`(0), `not ready`(2), `unknown`(3) 판정에 사용한
근거 등급을 표시하고 상세 JSON을 기록합니다. 리뷰는 참고 정보로 표시합니다.
[증거 브랜치와 수동 실행 워크플로](docs/integrations/local-runner-signing.md#deliver-the-signed-run-through-an-evidence-branch)를
사용해 서명된 실행을 전달하고 GitHub Actions에서 자문 판정을 확인할 수 있습니다.
대상 브랜치의 gate 정책에 `protected_producer_paths`를 설정하면 해당 패턴과
일치하는 증거 생성 경로가 변경된 PR은 gate 전체에서 `unknown`으로 판정합니다. 경로를 비교할 때
대소문자를 구분하지 않습니다. 설정 파일, 의존성 잠금 파일, 불러오는 스크립트 등
간접 입력도 포함하세요.
[Gate 정책 및 아티팩트 계약](docs/integrations/ci-gate.md)

## 워크스페이스 구성

| 패키지 | 역할 |
| --- | --- |
| `policy-contracts` | 엄격하고 버전이 관리되는 전송 타입 및 스키마 원본 타입 |
| `policy-native-contracts` | Native·debt ratchet v1 전송 타입·구조 검증·스키마·적합성 corpus; importer 없음 |
| `policy-native-verifier` | Typed 로컬 scope 조립·core 판정·독립형 debt ratchet; adapter 의존 및 권한 부여 없음 |
| `policy-core` | 결정론적 정책·출처·검토·센서·병합 평가 |
| `policy-cli` | GitHub Actions 자문 gate, 로컬 scope·병합 전 평가, 부채 ratchet 비교와 타입 객체 검사 |
| `policy-ci` | 권한 있는 GitHub Actions 평가 및 전용 검사 게시 |
| `evidence-collector` | 명시된 argv 실행을 제한하고 아티팩트 digest를 수집 |
| `github-adapter` | 자문 gate와 CI 통합에 사용하는 GitHub 관측 및 프로세스 어댑터 |
| `project-verification` | 프로젝트 프로필 검증·준비·실행·보고서 정규화 |
| `policy-native-importer` | Unix adapter 라이브러리와 명령: 원본·subject 검증, 공용 parser 재계산과 실패 자료 보존; scope 판정 없음 |
| `policy-sshsig` | controller와 gate가 함께 쓰는 등록된 하드웨어 키 및 SSH 서명 검증 규칙 |
| `policy-report-adapters` | 공용 TRX·Vitest·Jest·Playwright reader; `project_verification::reports`에서 재노출 |
| `policy-bootstrap` | 프로필의 트랜잭션 설치·복구·제거 |
| `policy-acceptance` | 네이티브 소비 프로젝트 fixture를 stage하고 실행하는 Rust harness |
| `xtask` | 스키마 생성 및 저장소·릴리스 검증 명령 |

## 스키마와 저장소 검증

다음 명령은 [`schemas/`](schemas/)에 체크인된 다섯 계약 스키마를 생성합니다.

```console
cargo run --locked -p xtask -- schema
```

이 명령은 워크스페이스 출력 디렉터리를 자체적으로 찾으므로, 저장소 밖에서도 Cargo의
`--manifest-path`로 실행할 수 있습니다. 생성 스키마, 공개 문서 표면, 소스 언어 잔여물,
워크스페이스 의존 방향과 path 의존 대상의 멤버 여부, 제공된 mutation 결과를 다음과
같이 검증합니다.

```console
cargo fetch --locked
cargo run --locked -p xtask -- check-residue
cargo run --locked -p xtask -- check-public-api target/doc schemas
cargo run --locked --offline -p xtask -- run-mutation-suite target/promotion-mutation
cargo run --locked --offline -p xtask -- check-mutation-suite target/promotion-mutation
cargo test --locked -p xtask
```

전체 실행은 core 권한 판정 모듈 여섯 개, controller, sshsig, gate-local 범위 비교,
workflow-source를 포함합니다.
실행 불가·미검출·시간 초과·불완전 결과를 거부하고, 필터 전 인벤토리를 모든 원본 및
타입이 유효한 대체 변형의 실행과 대조합니다. 매번 새 출력 디렉터리를 사용하세요.
개별 인벤토리용 `check-mutation-results OUTCOMES [--scope core|controller|sshsig|gate-local|workflow-source]`의
기본 범위는 core이며, 이 검사만으로 전체 실행 완료를 판정할 수 없습니다.
자세한 내용은 [mutation 계약과 명령](docs/promotion.md#mutation-generation-and-execution-contract)을 참고하세요.

`xtask rollback-drill`은 호출자가 제공한 정규화 snapshot만 비교합니다. GitHub를 조회하거나
변경하지 않습니다. 필수 인수와 실제 롤백 절차는
[프로모션 및 롤백](docs/promotion.md)에 설명되어 있습니다.

## 프로젝트 검증과 bootstrap

`project-verification`은 채택된 프로젝트 프로필과 검증된 소스 인벤토리로부터 로컬 관측값을
만듭니다. React/TypeScript, .NET, 풀스택 자산과 사용자 프로필을 지원하며 Vitest JSON,
호환 전용 Jest JSON, Playwright JSON, VSTest TRX 보고서를 정규화합니다. 이 결과는 로컬 자문용입니다. 권한 있는 결정을 뒷받침하려면
소비 프로젝트가 신뢰할 수 있는 CI 경로에 결과를 바인딩해야 합니다.

스키마 2의 의존성 감사는 선택한 그래프를 각각 검사합니다. npm 설치와 감사는
dev·optional·peer 의존성을 명시적으로 포함하여 npm 설정으로 누락되지 않도록 합니다.
네이티브 인수검증은 Vitest·TRX·Playwright 프로세스가 성공해도 빈 보고서나 누락된
보고서를 거부하고, 수정 후 새 head 검증과 이전 head 결과 거부를 확인합니다.

```console
cargo run --locked -p project-verification -- validate-profile bootstrap/templates/1.1.1/profiles/fullstack/profile.json
cargo run --locked -p project-verification -- schema
cargo run --locked -p project-verification -- prepare --input request.json
cargo run --locked -p project-verification -- run --input request.json
```

저장소 루트의 `profiles/fullstack/profile.json`은 센서 14개인 1.0.0 과거
자산으로 유지됩니다. 동결된 릴리스 1.0.2에는 `shared:dependencies`를 포함한
필수 센서 15개가 있습니다. 현재 프리셋 1.1.1은 프로필 schema 2를 사용하며 Unit·Integration
NuGet 감사를 각각 추가해 필수 센서가 17개입니다. Bootstrap 설치
후에는 선택된 `.policy/project-profile.json`을 검증하세요. 과거 자산과
현재 자산의 구분은 [프로필 자산 안내](profiles/README.md)를 참고하세요.

`policy-bootstrap`은 검토된 선택 설정을 기존 소비 프로젝트 디렉터리에 설치합니다. 적용 전
계획을 검사하고 저장하세요. `apply`는 파일을 변경하기 전에 계획을 다시 검증합니다.

```console
cargo run --locked -p policy-bootstrap -- inspect --target /absolute/project --profile fullstack --release 1.1.1 --component frontend=apps/web --component backend=apps/api
cargo run --locked -p policy-bootstrap -- plan --target /absolute/project --profile fullstack --release 1.1.1 --component frontend=apps/web --component backend=apps/api > /absolute/bootstrap-plan.json
cargo run --locked -p policy-bootstrap -- apply --plan /absolute/bootstrap-plan.json
```

`policy-acceptance`는 새 출력 디렉터리를 사용해야 합니다. `--provision`은 stage된 fixture에서
잠긴 의존성을 복원하고 브라우저를 준비하도록 허용합니다.

```console
cargo run --locked -p policy-acceptance -- run --profile fullstack --output /private/tmp/policy-acceptance-fullstack --provision
```

프로젝트에 이 도구를 적용하기 전 [프로젝트 검증](docs/integrations/project-verification.md),
[bootstrap](docs/integrations/bootstrap.md), [보고서 형식](docs/integrations/report-formats.md),
[소비 프로젝트 인수 검증](docs/integrations/acceptance.md)을 읽어 보세요. Svelte는
[Svelte 도입 안내](docs/integrations/svelte.md)부터 보세요.

## 로컬 코드 그래프

이 저장소는 Rust 소스 구조와 영향 분석을 위한 로컬 개발 보조 도구로
[CodeGraph](https://github.com/colbymchenry/codegraph)를 사용합니다. 이는 CI 입력,
정책 증거 또는 릴리스 승인 수단이 아닙니다. 생성되는 `.codegraph/` SQLite 인덱스는
의도적으로 Git에서 제외합니다.

CLI를 한 번 설치하고 Codex에 연결한 다음, 이 저장소의 인덱스를 생성하거나 갱신합니다.

```console
npm install -g @colbymchenry/codegraph
codegraph install --target=codex --location=global --yes
codegraph init
codegraph status
```

MCP 설치 뒤에는 Codex를 재시작하세요. 인덱스를 사용할 수 있으면 구조 관련 질문에는
`codegraph_explore` MCP 도구를 사용하고, CLI에서는
`codegraph explore "How does pre-merge evaluation flow?"` 또는
`codegraph impact PolicySnapshot` 같은 명령을 사용할 수 있습니다.

인덱스는 CodeGraph MCP daemon이 실행 중일 때만 자동 동기화되며, `codegraph status`는
뒤처진 인덱스도 "up to date"로 표시할 수 있습니다. 소스를 수정한 뒤에는
`codegraph sync`를 실행하거나, 선택적으로 로컬 hook을 설치합니다.

```console
printf '#!/bin/sh\ncommand -v codegraph >/dev/null && codegraph sync -q || true\n' > .git/hooks/post-commit
chmod +x .git/hooks/post-commit
```

## 지식 그래프

[`lat.md/`](lat.md/lat.md)는 [lat.md](https://github.com/vercel-labs/lat.md) 그래프로,
문서를 서로 연결하고 [`lat.md/kernel.md`](lat.md/kernel.md)에서 권한 판정 규칙을 Rust
심볼에 고정합니다. CodeGraph와 마찬가지로 탐색 보조 수단이며 정책 증거나 현재 상태의
근거가 아닙니다. CLI를 설치하고 변경할 때마다 링크와 코드 참조를 검증합니다.

```console
npm install -g --ignore-scripts lat.md@0.12.2
lat check
```

Release verification workflow의 `lat.md knowledge graph` job이 같은 버전으로 `lat check`를
실행하므로, 고정된 심볼의 이름이 바뀌거나 삭제되면 CI가 실패합니다. 유지 규칙은
[AGENTS.md](AGENTS.md)에 있습니다.

## CI 통합

현재 게시기는 `READY_TO_MERGE`를 `success`로, `BLOCKED`와 `INCONCLUSIVE`를
모두 `failure`로 게시하며 제목과 출력의 구분은 유지합니다. 전용 필수 검사만으로
차단하려면 소유자가 설치한 바이너리를 업데이트하고 기존 neutral 검사를 다시
게시해야 합니다. [마이그레이션 안내](action/README.md#results)를 참고하세요.

체크인된 복합 [GitHub Action](action/README.md)은 소유자가 미리 빌드·설치한 `policy-ci`를
절대 경로인 `executable-path` 입력으로 실행합니다(기본값 `/opt/policy-kernel/bin/policy-ci`).
runner가 제어하는 환경에서 정확한 GitHub workflow와
HEAD 신원을 검증하고 `policy-kernel/pre-merge` 검사를 게시합니다. 기여자가 제어하는
checkout에서 실행하거나 로컬 `policy-cli` 출력을 필수 검사로 취급해서는 안 됩니다.

`policy-ci`에는 `pre-merge`, `post-merge` 명령이 있고 authoritative 모드만 허용합니다.
필요한 runner 제어 관측값과 CLI 인수는 action 문서에 설명되어 있습니다.
[인증 컨트롤러 참조 구현](action/controller.md)은 독립 관측자와 제공자의 서명을 검증한 뒤
receipt를 발행합니다. 로컬 암호 테스트가 실제 제공자 서비스 배포를 입증하지는 않습니다.
정책 schema 2는 필수 knowledge를 명시할 수 있으며, 선언이 없는 정책은 계속 빈 knowledge를
허용합니다.

readiness에는 digest에 결합된 `required_reviews`를 갖춘 정책 schema 3–5가 필요합니다.
양수인 `minimum_reviewers`, `require_provider_independence: true`,
`allowed_providers`(빈 배열이면 모든 제공자 허용)를 명시합니다. Core는 서로 다른 승인
리뷰 실행만 정족수로 계산하며 waiver는 승인으로 계산하지 않습니다. V1/v2 문서의 바이트와
digest는 유지되지만, 새 digest 및 결합된 증거를 갖춘 v3로 명시적으로 재승인하기 전에는
`PK-POLICY-V3-MIGRATION-REQUIRED`로 fail closed 됩니다. 컨트롤러의
`minimum_reviewers`는 `max(2, 정책 minimum_reviewers)`와 같아야 합니다.
이는 소비 프로젝트 프로필의 자동 마이그레이션이나 운영 승인을 의미하지 않습니다.
[리뷰 요구사항 및 마이그레이션](docs/trust-model.md)을 참고하세요.

[정책 v5 범위 규칙](docs/integrations/policy-scope-v5.md)은 호출자가 제공한 변경 경로와 일치하는 규칙과,
어떤 경로 규칙과도 일치하지 않는 변경 경로가 있을 때 적용되는 기본값으로 필수 센서를
선택합니다. 라벨 규칙에는 `run-ci` 같은 ASCII 이름을 선언하며, 대소문자를 구분하지 않고
일치할 때 요구사항을 추가합니다. 두 목록의 완전성은 호출자가 책임집니다. V5는 호출자가
제공한 위험도를 사용하지 않습니다. V1–v4는 제공된 컨텍스트에 `risk`가 있어야 합니다.

추가된 [정책 v4 계약](docs/status.md#policy-v4-local-runner-contract)은 같은 리뷰 블록을
필수로 유지하고 `local_runner_evidence`를 선택 필드로 선언합니다. V1–v3는 이 필드를
거부하며 기존 바이트와 digest를 유지합니다. 증거 schema 1은 이제
`local_runner_attested`를 표현하지만, 이 등급은 CI급 허용 목록에 포함되지 않습니다.
Core는 v4 또는 v5가 명시적으로 허용하고 `ci_required_when`에 일치하지 않으며 로컬 유효 기간
안에 있는 센서·실행 증거에만 이 등급을 수용합니다. 실행 시작은 평가자 시계로 측정하며,
센서 관찰과 명령 digest로 연결한 실행 시작도 유효 기간 안에 있어야 합니다.
로컬 유효 기간을 늘려도 CI 증거의 전역 유효 기간은 늘어나지 않습니다.
잘못된 조건은 기본 닫힘으로 거부합니다. 리뷰·수정·agent-ready·지식에는 수용하지 않습니다.
정보성 사유 `PK-PROV-LOCAL-ATTESTED`는 digest에 포함되며 준비 판정을 낮추지 않지만
`SHIPPED`를 금지합니다. 권고 모드와 `local_untrusted` 동작은 유지됩니다.
[Schema-2 controller](action/controller.md#local-runner-verification)는 등록한 하드웨어
키 서명, 서명된 GitHub 관찰값과 승인된 template을 검증하고 scope를 재계산한 뒤
이 등급을 부여합니다. Schema 1과 로컬 증명이 없는 기존 서명 바이트는 유지됩니다.
Unix [`policy-local-attest` 어댑터](action/controller.md#issuing-a-local-attestation)는
충족된 결과의 요약과 진술 서명 바이트의 SHA-256을 보여 주고 소유자가 확인한 뒤에만
서명합니다. 종단 간 고정물 시험은 모의 GitHub로 참조 경로 전체를 검증합니다.
릴리스 바이너리의 OpenSSH 모드는 [키 등록과 gate 서명](docs/integrations/local-runner-signing.md)을
참고하세요.
실제 소비 프로젝트 운영과 승격에는 별도의 [배포 증거](docs/promotion.md)가 필요합니다.

정책 v4는 단일 소유자 저장소를 위한 독립 선택 규칙
[`owner_with_independent_agent_review`](docs/integrations/owner-review-policy-v4.md)도
지원합니다. 유효 기간 안의 소유자 승인 또는 명시적 승인 코멘트와 같은 head에 대한
독립 자동 승인 리뷰로 core 리뷰 판정을 충족할 수 있습니다. 명시적인 actor 신원과
CI급 증거가 필요하며 로컬 실행기 증거는 리뷰를 충족하지 못합니다. 이 옵션이 없으면
기존 정족수를 유지합니다. 참조 컨트롤러의 리뷰 하한과 배포된 통합은 바뀌지 않습니다.

## 추가 문서

- [아키텍처 명세](docs/archive/specs/2026-09-04-policy-kernel-extraction-design.md)
- [신뢰 모델](docs/trust-model.md)
- [프로모션 및 롤백 프로토콜](docs/promotion.md)
- [프로젝트 검증 및 bootstrap 설계](docs/archive/specs/2026-09-07-project-verification-bootstrap-design.md)
- [현재 상태](docs/status.md)
- [Task 색인](docs/tasks/README.md)
- [저장소 CI workflow](.github/workflows/)

## Native 로컬 scope

독립적으로 승인한 scope와 run/scope ID를 사용하여 쓰기가 끝난 artifact 전용
디렉터리를 import한 뒤, 내보낸 관찰을 평가합니다.

```sh
policy-native-importer --run-directory native-artifacts --output imported-run \
  --expected approved-scope.json --run native-run.json \
  --run-id independently-expected-run --scope-id independently-expected-scope
policy-cli evaluate-scope \
  --expected approved-scope.json --observations imported-run/observations.json
```

가져오기 도구는 아티팩트당 최대 64 MiB, 실행당 최대 256 MiB를 보존합니다.
테스트 클레임을 검증하거나 준비할 때 파싱하는 보고서는 파일당 최대 16 MiB입니다.
건너뛴 테스트는 scope 평가를 위해 보존하며, 빈 보고서와 재시도가 있는 보고서는
거부합니다. suite의 `allowed_skipped_tests`에는 건너뛸 수 있는 테스트의
`raw_identity` 문자열을 정확히 지정합니다. `maximum_skipped`는 항상 개수
상한으로 적용됩니다. 목록에 없는 테스트를 건너뛰면 실패하므로, 목록을 생략하거나
`[]`로 두면 건너뛰기를 허용하지 않습니다.
xUnit TRX 실행 경고의 내용이 건너뛰기 알림 하나뿐이고 그 알림이 같은 보고서에서
`NotExecuted`로 기록된 테스트의 `testName`과 정확히 일치하면 해당 경고는
실행 성공 여부에 영향을 주지 않습니다.
그 외 실행 경고가 있는 suite는 non-pass로 유지합니다.

Native Contracts는 [.NET 10 및 .NET 11 정식 SDK가 생성한 VSTest TRX 보고서](docs/integrations/report-formats.md#trx)를
지원합니다. 두 SDK에서 생성한 xUnit 보고서로 테스트 통과, 실패, 명시적 건너뛰기를 검증합니다.

종료 코드는 **0** 충족, **2** 유효한 non-pass, **64** 잘못되거나 불완전한
입력입니다. 파일 하나만 `-`로 지정하여 stdin을 사용할 수 있습니다.
출력은 `LocalScopeResultV1`이며 trust는 `local_untrusted`, review는 `unmet`입니다.
JSON 전용 명령은 typed 일관성을 검사하며 원본 진위를 인증하지 않습니다.
Pre-merge 또는 ReadyToMerge 판정을 만들지 않으며 기존 `evaluate-pre`의
0/2/3/64 종료 코드는 유지합니다. [Native 계약 안내](docs/integrations/native-contracts-v1.md)를 참고하세요.

Importer 명령과 CI gate는 같은 Unix 라이브러리를 사용합니다.
Importer 종료 코드는 **0** 검증된 import, **2** issue를
`import.json`에 보존한 거절, **64** 잘못된 인자·문서 또는 파일시스템 오류입니다.
검증된 import만 `observations.json`을 내보내며, 종료 0 자체가 scope 충족을
뜻하지는 않습니다. 입력 JSON은 artifact 디렉터리 밖에 두고, output은 기존
symlink 없는 부모 아래에 새로 만들며 입력과 겹치지 않아야 합니다.
[명령 계약](docs/integrations/native-contracts-v1.md#native-import-command)을 참고하세요.

`test_observations`와 `mappings`가 빈 envelope에는 반복 가능한
`--report OBSERVATION=ARTIFACT` 옵션으로 importer와 같은 TRX·Vitest·Playwright
parser를 사용해 typed claim을 생성할 수 있습니다. Artifact와 원본 바이트 digest는
미리 선언해야 합니다. `--map REQUIREMENT=SUITE`는 해당 suite의 실행된 모든 테스트가
요구사항을 다룬다는 명시적 주장입니다. 같은 요구사항에 여러 suite를 연결하려면
반복해서 지정합니다. Mapping을 자동 추론하지 않습니다. 생성한 claim은
`imported-run/run.json`에 보존하고 정상 import 검증을 거칩니다.
소비 프로젝트에 Rust 코드나 별도 report parser가 필요하지 않습니다.

원본 report 하나는 observation 하나에 대응합니다. 여러 프로젝트를 실행한
`dotnet test`는 TRX마다 별도 observation을 만들고, 프로젝트별 observation/execution
ID와 `ExpectedScopeV1`의 독립적으로 승인한 suite/parser binding을 사용합니다:

```sh
policy-native-importer --run-directory native-artifacts --output imported-run \
  --expected approved-scope.json --run native-run.json \
  --run-id independently-expected-run --scope-id independently-expected-scope \
  --report backend-domain=domain-trx --report backend-api=api-trx \
  --map AC-1=backend-domain --map AC-1=backend-api
```

Report/observation 중복 선택, 안전하지 않은 경로, hash 불일치, 잘못된 report는
출력을 만들기 전에 종료 64로 거절합니다. 실패 테스트와 parser 수준 실패는
scope 평가에서도 non-pass로 유지합니다.
[Claim 생성 안내](docs/integrations/native-contracts-v1.md#claim-preparation-from-raw-reports)를 참고하세요.

추가된 `LocalAttestationV1` 진술과 `SignedLocalAttestationV1` 봉투는 로컬 실행기의
전송 데이터와 구조 검증을 정의합니다. Scope-template digest는 source subject와
평가 시각을 제외합니다. 이 계약은 서명·서명 검증·readiness 권한 부여를 수행하지
않으며 기존 scope 문서와 스키마는 유지합니다.

### 고정된 native 바이너리 설치

[Release workflow](.github/workflows/release-binaries.yml)는 Rust 1.95.0과
`--locked`로 macOS arm64와 Linux x64용 명령을 빌드합니다.
v0.1.6 배포에는 대상별 `policy-cli`, `policy-native-importer`,
`policy-local-attest`와 `SHA256SUMS`, `SOURCE_COMMIT`가 포함됩니다.
Linux 빌드는 Ubuntu 22.04/glibc 2.35, macOS 빌드는 macOS 15를
사용합니다. Windows x64에서는 WSL2에서 Linux x64 바이너리를 실행할 수 있습니다.

프로세스 검사 요구사항을 지원하는 `v0.1.4`가 게시되었습니다.
이 버전을 설치하려면 빈 다운로드 디렉터리에서 아래 예제를 실행합니다.

```sh
set -eu
tag=v0.1.4
target=aarch64-apple-darwin # Linux x64: x86_64-unknown-linux-gnu
base="https://github.com/FlitCatz/policy-kernel/releases/download/$tag"
for file in "policy-cli-$target" "policy-native-importer-$target" SOURCE_COMMIT SHA256SUMS; do
  curl --fail --location --output "$file" "$base/$file"
done
shasum -a 256 --check --strict --ignore-missing SHA256SUMS
# Linux alternative: sha256sum --check --strict --ignore-missing SHA256SUMS
install_dir="$HOME/.local/bin"
mkdir -p "$install_dir"
install -m 755 "policy-cli-$target" "$install_dir/policy-cli"
install -m 755 "policy-native-importer-$target" "$install_dir/policy-native-importer"
```

`SOURCE_COMMIT`가 검토한 태그의 커밋과 같은지 확인하고, 소비 프로젝트 설정에
태그와 해당 플랫폼 실행 파일 두 개의 SHA-256을 고정하세요. 반복 CI 설치에서는
버전 관리에 저장한 checksum 항목으로 검증하세요. `latest`나 실행마다
소스 빌드하는 방식은 사용하지 않습니다. 다운로드한 checksum은 바이트를 검증하며
게시자의 진위를 독립적으로 인증하지는 않습니다.
[릴리스 계약](docs/integrations/native-contracts-v1.md#pinned-binary-releases)을 참고하세요.
