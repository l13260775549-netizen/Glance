# Code signing policy · 签名与来源政策

## What to expect

| Distribution | Publisher trust | Build provenance since v0.4.3 |
| --- | --- | --- |
| Windows x64 ZIP | `Glance.exe` has no Authenticode publisher signature. SmartScreen can warn about unfamiliar files. | ZIP and extracted EXE |
| macOS universal ZIP and DMG | `Glance.app` is ad hoc signed. It has no Apple Developer ID signature or notarization. macOS can block it. | ZIP, DMG and the executable inside the app |

Official binaries are built from this public repository by the [release workflow](.github/workflows/stage-release.yml) on standard GitHub-hosted runners. The workflow checks the files, generates GitHub build attestations, verifies the workflow and source commit, and uploads to a matching draft only. The release owner checks every download before publishing. Each change to a published binary calls for a new version and new attestations. The ZIP files that GitHub generates automatically from source tags are separate from the binary downloads.

## Verify a download

1. From the [release page](https://github.com/l13260775549-netizen/Glance/releases), download the installer and `SHA256SUMS.txt` for the same version. Compare the full SHA-256 digest with the line for the exact filename. The checksum file lists the three application downloads.
2. To verify build provenance, use a recent [GitHub CLI](https://cli.github.com/manual/gh_attestation_verify). Sign in with `gh auth login` if needed. In the download folder, run the line for your file. The checks bind a file to this repository and workflow and require a GitHub-hosted runner.

```text
gh attestation verify Glance-Windows-x64.zip --repo l13260775549-netizen/Glance --signer-workflow l13260775549-netizen/Glance/.github/workflows/stage-release.yml --source-ref refs/heads/main --deny-self-hosted-runners
gh attestation verify Glance-macOS-Universal.dmg --repo l13260775549-netizen/Glance --signer-workflow l13260775549-netizen/Glance/.github/workflows/stage-release.yml --source-ref refs/heads/main --deny-self-hosted-runners
gh attestation verify Glance-macOS-Universal.zip --repo l13260775549-netizen/Glance --signer-workflow l13260775549-netizen/Glance/.github/workflows/stage-release.yml --source-ref refs/heads/main --deny-self-hosted-runners
```

3. For an exact release, add `--source-digest` followed by the full 40-character commit ID for the release tag. You can also replace the archive path with `Glance.exe` or `Glance.app/Contents/MacOS/Glance`. Each executable is attested before upload.
4. A successful attestation identifies the build source. It does not certify that software is safe, grant Windows publisher trust or provide Apple notarization. Stop if validation fails, the file is reported as damaged or the OS detects malware. See [Security](SECURITY.md).

## 下载安装前

在[正式发布页](https://github.com/l13260775549-netizen/Glance/releases)选择相同版本的安装包与 `SHA256SUMS.txt`。逐字核对文件名与完整校验值。在下载文件夹中执行上面对应的命令，可验证发布包来自哪个仓库和工作流。严格核对版本时，在命令末尾追加 `--source-digest` 和发布标签对应的完整提交号。也可用同一命令核对解压后的可执行文件。

Windows 版当前没有受信任的发行商签名，Mac 版使用本地临时签名，未经 Apple 公证。系统仍可能提示。不要因来源证明有效而忽略恶意软件告警。详见[首次打开](docs/使用说明.md#第一次打开)与[隐私说明](PRIVACY.md)。

## Responsibilities and signing status

- Repository owner and release approver — [@l13260775549-netizen](https://github.com/l13260775549-netizen). The owner reviews changes to the release workflow, accepts contributions and decides when to publish. Contributors submit proposed changes for review.
- Build service — GitHub Actions. Checkout credentials are not persisted. Manual staging is limited to the public repository's main branch. The designated draft must match the version and exact commit. Neither test data from real accounts nor private signing keys are required.
- No signing provider has been approved for this release. A future external signature would require verified build origin and explicit approval for each release. Certificate attribution will be added when a provider has granted and performed signing.

[Privacy policy](PRIVACY.md) · [Security policy](SECURITY.md) · [GitHub artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations)
