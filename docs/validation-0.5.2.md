# 0.5.2 validation

Previous Windows run 49590760076 failed before compilation when Cargo checked out the pinned XRF repository: Windows path too long. Rust installation succeeded. This update sets short Cargo and target directories (D:\c and D:\t) on the hosted Windows runner and enables Git long paths. The actual success of this correction requires a new run.

Additional changes: normalize remaining WGSL struct syntax, aspect-aware orbit distance, first-frame log marker, list installed model paths, strict CPU check of OGF and referenced DDS (no silent white fallback), cumulative scene byte budget before GPU upload, scripted retail test. These are source changes, not verified GPU results.

After a successful build, extract the CI artifact and run PowerShell from the extracted directory:

    .\scripts\Test-RetailModel.ps1 -Game 'C:\Games\STALKER'
    .\scripts\Test-RetailModel.ps1 -Game 'C:\Games\STALKER' -Model 'meshes\actual-model.ogf'

Select an actual listed model. Check appearance and arrow keys/W/S manually, then close with Escape. The first-frame marker reports presentation, not image correctness. No original assets are bundled and no test of original models is claimed.
