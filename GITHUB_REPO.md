# GitHub Repository Management

## Repository Info
- **Name**: Claude-Rust
- **Owner**: akaJoeKerr
- **URL**: https://github.com/akaJoeKerr/Claude-Rust
- **Created**: 2026-04-10
- **Type**: Public

## Remote Configuration
```bash
git remote add origin git@github.com:akaJoeKerr/Claude-Rust.git
# Remote already configured
```

## Branch Information
- Default branch: master
- Current branch: master (tracking origin/master)

## GitHub CLI Commands Reference

### Repository Operations
```bash
# Create repo (from current directory)
gh repo create Claude-Rust --public --source=. --remote=origin --push

# Create repo from existing directory
gh repo create Claude-Rust --public --source=/path/to/project

# Create private repo
gh repo create Claude-Rust --private
```

### Common Push Commands
```bash
# Push current branch
git push origin

# Push all branches
git push --all origin

# Force push (use with caution)
git push --force origin

# Push and set upstream
git push -u origin master
```

### Pull Commands
```bash
# Pull from remote
git pull origin

# Pull specific branch
git pull origin master

# Fetch all branches
git fetch --all
```

### Repository Management
```bash
# View repo info
gh repo view akaJoeKerr/Claude-Rust

# View all repos
gh repo list

# Set default repo
gh repo set-default akaJoeKerr/Claude-Rust

# Delete repo (requires confirmation)
gh repo delete akaJoeKerr/Claude-Rust
```

### Issue and PR Management
```bash
# Create issue
gh issue create --repo akaJoeKerr/Claude-Rust --title "Bug fix" --body "Description"

# List issues
gh issue list --repo akaJoeKerr/Claude-Rust

# Create PR
gh pr create --title "New feature" --body "Description" --base main --head feature-branch

# List PRs
gh pr list --repo akaJoeKerr/Claude-Rust

# Merge PR
gh pr merge --repo akaJoeKerr/Claude-Rust --merge <pr-number>
```

### Release Management
```bash
# Create release
gh release create v0.1.0 --title "Initial Release" --notes "Release notes"

# List releases
gh release list --repo akaJoeKerr/Claude-Rust

# Download release
gh release download v0.1.0 --repo akaJoeKerr/Claude-Rust
```

## GitHub Workflows

### Development Workflow
```bash
# 1. Create feature branch
git checkout -b feature-name

# 2. Make changes and commit
git add .
git commit -m "Add feature"

# 3. Push to remote
git push -u origin feature-name

# 4. Create PR (interactive)
gh pr create --title "Add feature" --body "Implementation details"

# 5. After merge, delete branch
git checkout master
git pull origin master
git branch -d feature-name
git push origin --delete feature-name
```

### Hotfix Workflow
```bash
# 1. Create hotfix branch
git checkout -b hotfix-critical-bug

# 2. Make changes and commit
git add .
git commit -m "Fix critical bug"

# 3. Push and create PR
git push -u origin hotfix-critical-bug
gh pr create --title "Fix critical bug" --body "Bug fix details"

# 4. Merge and cleanup
# After PR merged:
git checkout master
git pull origin master
git branch -d hotfix-critical-bug
git push origin --delete hotfix-critical-bug
```

## Project-specific Notes

### Claude-Rust Project
- **Primary branch**: master
- **Language**: Rust
- **Framework**: Tokio, RatatUI
- **Build**: cargo build --release

### Build and Deploy
```bash
# Build release
cargo build --release

# Binary location: target/release/joker

# Tag release
git tag -a v0.1.0 -m "Release version 0.1.0"
git push origin --tags

# Create GitHub release
gh release create v0.1.0 --title "Joker v0.1.0" --notes "See CHANGELOG.md for details"
```

## Environment Variables
```bash
# GitHub token (if needed for automated scripts)
export GH_TOKEN="your_github_token"

# Or use gh auth login (recommended)
```

## SSH vs HTTPS

Using SSH (current protocol):
```bash
git remote set-url origin git@github.com:akaJoeKerr/Claude-Rust.git
```

Using HTTPS (if needed):
```bash
git remote set-url origin https://github.com/akaJoeKerr/Claude-Rust.git
```

## Summary Statistics
- **Initial commit**: 9648dff
- **Files committed**: 98
- **Lines of code**: 26,111
- **Main programming language**: Rust
