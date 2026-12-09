<p align="center">
  <img src="app/icons/icon.png" width="128" height="128" alt="조례안 생성기 아이콘">
</p>

<h1 align="center">조례안 생성기</h1>

<p align="center">
  현행 조례를 불러와 고치면 입법예고 공고문ㆍ조례안ㆍ신구조문대비표ㆍ의안을 한글 파일(HWPX)로 만들어 줍니다.
</p>

<p align="center">
  <a href="https://github.com/diopterme/OrdinanceDrafter/releases/latest"><img src="https://img.shields.io/github/v/release/diopterme/OrdinanceDrafter?include_prereleases" alt="최신 버전"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS-lightgrey" alt="Windows | macOS">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT 라이선스"></a>
</p>

<p align="center">
  <a href="https://github.com/diopterme/OrdinanceDrafter/releases/latest"><img src="https://img.shields.io/badge/다운로드-Windows%2010%2F11-0078d4?style=for-the-badge" alt="Windows 다운로드"></a>
  <a href="https://github.com/diopterme/OrdinanceDrafter/releases/latest"><img src="https://img.shields.io/badge/다운로드-macOS%20(M1%20이후)-000000?style=for-the-badge" alt="macOS 다운로드"></a>
</p>

시ㆍ군ㆍ구 담당자와 의회 사무국이 쓰려고 만든 프로그램입니다. 개정문, 대비표, 부칙은 법제처 「법제업무편람」에 맞춰 씁니다.

아직 시험판입니다. 만든 서류는 내보내기 전에 꼭 직접 확인하세요.

![가운데 칸에서 제3조의 「6개월」을 「3개월」로 고치자, 오른쪽에 개정문이 저절로 써진 화면](docs/images/write.png)

<sub>조문을 고치면 오른쪽에 개정문이 바로 써집니다. 화면의 조례는 예시로 불러온 「양평군 출산장려금 지원 조례」입니다.</sub>

## 만든 까닭

조례 하나 고치려고 법령안편집기를 켜 본 사람이라면 알 겁니다.

설치된 한글과 버전이 맞지 않으면 실행되지 않습니다. 버전을 맞춰 놓아도 업데이트를 한 번 하면 또 실행되지 않습니다. 입법예고 날짜는 다가오는데, 서류를 쓰기도 전에 프로그램을 다시 띄우느라 시간을 씁니다.

실행되더라도 느립니다. 조문을 하나 고칠 때마다 기다려야 합니다.

틀린 곳이 보여도 간단한 수정조차 할 수 없습니다. 프로그램이 정한 방식대로만 써야 합니다. 쓰는 사람보다 만드는 쪽의 편의에 맞춘 프로그램입니다.

그래서 직접 만들었습니다. 이 프로그램은 한글이 없어도 실행됩니다. 만든 한글 파일(HWPX)은 한글에서 자유롭게 고칠 수 있습니다.

## 할 수 있는 일

- **조례 불러오기.** 이름으로 국가법령정보센터에서 현행 조례를 찾아 받습니다. 인터넷이 막혀 있으면 자치법규정보시스템에서 「저장 → 텍스트」로 받은 파일을 넣습니다. 찾는 조례가 없으면 적은 이름으로 새 조례(제정)를 시작합니다.
- **고치기.** 일부개정, 전부개정, 폐지, 제정을 고릅니다. 조문을 고치면 개정문과 대비표를 저절로 씁니다. 예전 부칙 고치기, 별표의 한 칸만 고치기, 다른 조례를 함께 고치는 부칙 문장도 씁니다.
- **서류 만들기.** 아래 네 가지를 한글 파일로 만듭니다.
  - 단체장 입법예고: 공고문, 의견서 양식, 조례안, 신구조문대비표(폐지면 현행 전문)
  - 의회 입법예고
  - 단체장 제출 의안
  - 의원 발의 의안
- **검토.** 형식ㆍ조문ㆍ용어ㆍ맞춤법ㆍ서류 검사를 하고, 이 조례를 인용한 다른 자치법규를 찾습니다. 인용한 법령의 조문 글, 다른 시ㆍ군의 같은 조, 조문마다 바뀐 이력도 볼 수 있습니다.
- **저장.** 작업은 `.ordinance` 파일로 저장해 나중에 이어서 고칩니다.

## 설치

[Releases](https://github.com/diopterme/OrdinanceDrafter/releases/latest)에서 최신 설치 파일을 받으세요.

| 운영체제 | 파일 | 설치 |
| --- | --- | --- |
| Windows 10ㆍ11 (64비트) | `OrdinanceDrafter_<버전>_x64-setup.exe` | 받아 실행합니다. 내 계정에만 설치되어 관리자 권한이 없어도 됩니다. |
| macOS (M1 이후) | `OrdinanceDrafter_<버전>_aarch64.dmg` | 열어서 응용 프로그램 폴더로 끌어 놓습니다. 애플 서명ㆍ공증을 받았습니다. |

- Windows 설치 파일은 코드 서명을 하지 않아서 "Windows의 PC 보호" 창이 뜹니다. **추가 정보**를 누르고 **실행**을 누르세요.
- 화면은 Windows에 들어 있는 WebView2로 그립니다. Windows 10ㆍ11에는 대부분 이미 있습니다. 없는 PC에서는 설치할 때 인터넷으로 받습니다.
- 회사 PC에 설치하기 전에 기관의 프로그램 설치 규정을 확인하세요.

## 쓰는 법

1. 처음 실행하면 지역(예: ○○군)을 적습니다. 공고문에 쓸 기관 이름과 단체장 이름이 여기서 정해집니다.
2. 조례 이름을 적고 찾기를 누릅니다. 있는 조례면 받아 와 일부개정ㆍ전부개정ㆍ폐지를 고르고, 없는 조례면 그 이름으로 새로 만듭니다(제정). 인터넷이 안 되면 텍스트 파일을 넣습니다.

   ![조례 이름을 적고 찾자 현행 조례를 받아 와 일부개정ㆍ전부개정ㆍ폐지 가운데 고르게 하는 첫 화면](docs/images/home.png)

3. 조문을 고칩니다. 오른쪽에 개정문과 대비표가 바로 보입니다. 아래는 「대비표」 탭을 누른 모습입니다.

   ![고친 제3조의 현행과 개정안을 나란히 놓고 바뀐 곳에 밑줄을 친 신ㆍ구조문대비표](docs/images/table.png)

4. 「검토」 탭에서 검사를 돌려 고칠 곳을 확인합니다. 아래는 용어 검사가 「익일부터」를 「이튿날부터」나 「다음 날부터」로 바꾸라고 알려 주는 모습입니다.

   ![용어 검사 결과 표에 「익일부터」와 추천 말이 나오고, 아래에서 골라 바꾸기를 누를 수 있는 검토 화면](docs/images/review.png)

5. 「서류 만들기」에서 서류를 고르고 빈 칸을 채운 뒤 한글 파일로 만듭니다. 오른쪽에서 서류 모양을 미리 봅니다.

   ![입법예고문 카드를 고르고 공고일을 채우자 오른쪽에 입법예고문 모양이 보이는 서류 만들기 화면](docs/images/docs.png)

화면의 연락처(○○과, 000-000-0000 따위)는 설정에서 바꾸기 전의 빈 값입니다.

단축키는 도움말 → 단축키 모음에 있습니다.

## 맞춤법 교정기

맞춤법 검사는 따로 받는 교정기(약 500MB)를 씁니다. 처음 맞춤법 검사를 누르면 받을지 묻습니다. 받은 뒤에는 인터넷 없이 이 PC 안에서만 돌아갑니다.

교정기는 [dadeum-gec-base](https://huggingface.co/onelastkissforme/dadeum-gec-base)이고, CC BY-SA 4.0 조건을 따릅니다.

## 개인정보

고치는 조례 글은 이 PC 밖으로 보내지 않습니다. 인터넷을 쓰는 곳은 아래 둘뿐입니다.

- 조례를 찾고 받을 때: 국가법령정보센터(law.go.kr)에 조례 이름이나 번호를 보냅니다.
- 맞춤법 교정기를 받을 때: Hugging Face에서 공개 파일을 받습니다. 판을 고정해 두고 파일마다 SHA-256으로 확인합니다.

## 의견 보내기

안 되는 곳이나 있었으면 하는 기능은 [GitHub Issues](https://github.com/diopterme/OrdinanceDrafter/issues)에 남기거나 diopterme@gmail.com으로 보내 주세요. 프로그램의 도움말 → 의견 보내기에서도 판 번호가 채워진 글을 바로 쓸 수 있습니다.

## 직접 빌드하기

Rust(stable), Windows는 Visual Studio C++ Build Tools가 필요합니다.

```
git clone https://github.com/diopterme/OrdinanceDrafter.git
cd OrdinanceDrafter
cargo run -p ordinance-app --release
```

| 할 일 | 명령 |
| --- | --- |
| 시험 | `cargo test --workspace` |
| 견본 한글 파일 출력 (`sample/hwpx_out/`) | `cargo run -p ordinance-hwpx --example export_samples` |
| 설치 파일 (`target/release/bundle/`) | `cargo install tauri-cli` 뒤 `app` 폴더에서 `cargo tauri build` |

폴더 구성:

| 폴더 | 내용 |
| --- | --- |
| `crates/core` | 조례 읽기, 개정문ㆍ대비표ㆍ부칙 쓰기, 검사 |
| `crates/hwpx` | 한글 파일(HWPX) 만들기 |
| `crates/spell` | 맞춤법 교정기 받기와 돌리기 |
| `app` | 화면(Tauri). 화면 글은 `app/ui` |
| `docs` | 규칙과 설계 문서 |

## 라이선스

[MIT](LICENSE). 맞춤법 교정기는 따로 받는 파일이고 CC BY-SA 4.0을 따릅니다.
