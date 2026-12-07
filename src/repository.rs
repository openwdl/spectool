//! Faculties for interacting with the `openwdl/wdl` repository.

use std::path::Path;
use std::path::PathBuf;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use bon::Builder;
use git2::FetchOptions;
use tracing::info;

/// The default branch to checkout.
// NOTE: keep this in sync with the `--branch` help in `src/command/test.rs`.
const DEFAULT_BRANCH: &str = "wdl-1.4";

/// The WDL specification repository.
#[derive(Builder)]
#[builder(builder_type = Builder)]
pub struct Repository {
    /// The local directory.
    ///
    /// When this is not set, a temporary directory is created upon checkout. A
    /// directory that is empty or does not exist yet is cloned into.
    // NOTE: this is not created as a default with the `bon` builder because we don't
    // want to create a new temporary directory with every test.
    local_dir: Option<PathBuf>,

    /// The branch to check out.
    #[builder(into)]
    branch: Option<String>,

    /// The commit to check out.
    #[builder(into)]
    commit: Option<String>,

    /// The remote url.
    #[builder(into)]
    url: String,
}

impl Repository {
    /// Checks out the repository and returns a [`git2::Repository`].
    pub fn checkout(self) -> Result<(git2::Repository, PathBuf)> {
        let path = self.local_dir.clone().unwrap_or_else(|| {
            // SAFETY: on all the platforms we support, we expect a temporary
            // directory to be able to be created.
            let path = tempfile::tempdir()
                .expect("tempdir to create")
                .keep()
                .join("wdl");

            info!(
                "created temporary directory for repository at `{}`",
                path.display()
            );

            path
        });

        // An empty directory has no repository to reuse, so it is cloned into
        // like a directory that does not exist yet.
        let is_empty_dir = path
            .read_dir()
            .is_ok_and(|mut entries| entries.next().is_none());

        if path.exists() && !is_empty_dir {
            // If the directory already exists and is not empty, that directory
            // is assumed to be the git repository checked out on a different run.
            info!("using existing git repository");
            let repo = git2::Repository::open(&path)?;

            if let Some(rev) = self.commit {
                checkout_commit(&repo, &rev).with_context(|| {
                    format!(
                        "failed to checkout `{rev}` in existing repository at `{}`",
                        path.display()
                    )
                })?;
            } else if let Some(branch) = self.branch {
                checkout_branch(&repo, &branch).with_context(|| {
                    format!(
                        "failed to checkout `{branch}` in existing repository at `{}`",
                        path.display()
                    )
                })?;
            }

            return Ok((repo, path));
        }

        let repo = if let Some(rev) = self.commit {
            info!("creating new git repository at commit `{rev}`");
            let repo = git2::build::RepoBuilder::new().clone(&self.url, &path)?;
            checkout_commit(&repo, &rev)?;
            repo
        } else {
            let branch = self.branch.as_deref().unwrap_or(DEFAULT_BRANCH);

            info!("creating new git repository with branch `{branch}`");
            let mut fetch_options = FetchOptions::new();
            fetch_options.depth(1);

            git2::build::RepoBuilder::new()
                .branch(branch)
                .fetch_options(fetch_options)
                .clone(&self.url, &path)?
        };

        Ok((repo, path))
    }

    /// Gets a reference to the local directory.
    pub fn local_dir(&self) -> Option<&Path> {
        self.local_dir.as_deref()
    }

    /// Gets a reference to the URL.
    pub fn url(&self) -> &str {
        &self.url
    }
}

/// Returns an error if the repository has uncommitted changes.
fn ensure_clean(repo: &git2::Repository) -> Result<()> {
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(false);
    let statuses = repo
        .statuses(Some(&mut opts))
        .context("failed to check repository status")?;

    if !statuses.is_empty() {
        bail!("repository has uncommitted changes");
    }

    Ok(())
}

/// Checks out a commit object.
///
/// If `refname` is provided, this will point HEAD at that ref. Otherwise, HEAD will be detached.
fn checkout_object(
    repo: &git2::Repository,
    commit: &git2::Commit<'_>,
    refname: Option<&str>,
) -> Result<()> {
    ensure_clean(repo)?;

    let mut co = git2::build::CheckoutBuilder::new();
    co.safe();

    repo.checkout_tree(commit.as_object(), Some(&mut co))
        .context("failed to checkout tree")?;

    match refname {
        Some(name) => repo
            .set_head(name)
            .with_context(|| format!("failed to set HEAD to `{name}`"))?,
        None => repo
            .set_head_detached(commit.id())
            .context("failed to detach HEAD")?,
    }

    Ok(())
}

/// Attempt to checkout a specific commit.
fn checkout_commit(repo: &git2::Repository, rev: &str) -> Result<()> {
    let expected = repo
        .revparse_single(rev)
        .and_then(|obj| obj.peel_to_commit())
        .with_context(|| format!("failed to resolve commit `{rev}`"))?;
    let actual = repo
        .head()
        .and_then(|head| head.peel_to_commit())
        .context("failed to resolve HEAD")?;

    if actual.id() != expected.id() {
        checkout_object(repo, &expected, None).with_context(|| {
            format!(
                "repository is at commit `{}`, not `{}`",
                actual.id(),
                expected.id()
            )
        })?;
    }

    Ok(())
}

/// Attempt to checkout a specific branch or ref.
fn checkout_branch(repo: &git2::Repository, branch: &str) -> Result<()> {
    let head = repo.head().context("failed to resolve HEAD")?;

    if head.is_branch() && head.shorthand().ok() == Some(branch) {
        return Ok(());
    }

    if let Ok(local_branch) = repo.find_branch(branch, git2::BranchType::Local) {
        let refname = local_branch
            .get()
            .name()
            .with_context(|| format!("branch `{branch}` has an invalid reference name"))?;
        let commit = local_branch
            .get()
            .peel_to_commit()
            .with_context(|| format!("failed to resolve branch `{branch}`"))?;

        return checkout_object(repo, &commit, Some(refname))
            .with_context(|| format!("failed to checkout branch `{branch}`"));
    }

    // First try to find `origin/<branch>`
    let remote_branch = repo
        .find_branch(&format!("origin/{branch}"), git2::BranchType::Remote)
        .and_then(|b| b.into_reference().peel_to_commit());

    // Or fallback to an arbitrary ref (e.g., if the user passes in `origin/<branch>` explicitly)
    let rev = remote_branch.or_else(|_| {
        repo.revparse_single(branch)
            .and_then(|obj| obj.peel_to_commit())
    });

    let expected = rev.with_context(|| format!("failed to resolve branch `{branch}`"))?;
    let actual = head.peel_to_commit().context("failed to resolve HEAD")?;

    if actual.id() != expected.id() {
        checkout_object(repo, &expected, None)
            .with_context(|| format!("failed to checkout `{branch}`"))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use git2::Oid;
    use git2::RepositoryInitOptions;
    use git2::Signature;
    use git2::Time;

    use super::*;

    struct TestRepo {
        dir: tempfile::TempDir,
        main_commits: [Oid; 2],
        other_commits: [Oid; 2],
    }

    /// Sets up a new test repo.
    ///
    /// The repo has two branches: `main` and `other`, each with two commits.
    /// Every commit tracks a single file, `SPEC.md`.
    fn new_repo() -> TestRepo {
        fn new_commit(repo: &git2::Repository, message: &str, parents: &[Oid]) -> Oid {
            let signature = Signature::new("foo", "foo@example.com", &Time::new(0, 0)).unwrap();

            let parents = parents
                .iter()
                .map(|parent| repo.find_commit(*parent).unwrap())
                .collect::<Vec<_>>();
            let parent_refs = parents.iter().collect::<Vec<_>>();

            let mut index = repo.index().unwrap();
            let tree_id = index.write_tree().unwrap();
            let tree = repo.find_tree(tree_id).unwrap();

            repo.commit(
                Some("HEAD"),
                &signature,
                &signature,
                message,
                &tree,
                &parent_refs,
            )
            .unwrap()
        }

        let dir = tempfile::tempdir().unwrap();
        let mut init_opts = RepositoryInitOptions::new();
        init_opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir.path(), &init_opts).unwrap();

        std::fs::write(dir.path().join("SPEC.md"), "spec").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("SPEC.md")).unwrap();
        index.write().unwrap();

        let main_1 = new_commit(&repo, "initial commit", &[]);
        let main_2 = new_commit(&repo, "next commit", &[main_1]);

        repo.branch("other", &repo.find_commit(main_2).unwrap(), false)
            .unwrap();
        repo.set_head("refs/heads/other").unwrap();

        let other_branch_1 = new_commit(&repo, "something else", &[main_2]);
        let other_branch_2 = new_commit(&repo, "improvements", &[other_branch_1]);

        repo.set_head("refs/heads/main").unwrap();
        repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();

        TestRepo {
            dir,
            main_commits: [main_1, main_2],
            other_commits: [other_branch_1, other_branch_2],
        }
    }

    #[test]
    fn url_is_set() {
        let repo = Repository::builder()
            .branch("main")
            .url("https://github.com/example/repo.git")
            .build();

        assert!(repo.local_dir.is_none());
        assert_eq!(repo.url(), "https://github.com/example/repo.git");
    }

    #[test]
    fn checkout_by_branch() {
        let local_repo = new_repo();

        // Already on `main`
        let (repo, path) = Repository::builder()
            .branch("main")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert_eq!(path, local_repo.dir.path());
        assert_eq!(repo.head().unwrap().shorthand().unwrap(), "main");
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.main_commits[1]
        );

        // Switch to `other`
        let (repo, _) = Repository::builder()
            .branch("other")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert_eq!(repo.head().unwrap().shorthand().unwrap(), "other");
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.other_commits[1]
        );

        // Switch back to `main`
        let (repo, _) = Repository::builder()
            .branch("main")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert_eq!(repo.head().unwrap().shorthand().unwrap(), "main");
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.main_commits[1]
        );
    }

    #[test]
    fn unknown_branches_fail() {
        let local_repo = new_repo();

        let res = Repository::builder()
            .branch("nonexistent")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout();
        assert!(res.is_err());
    }

    #[test]
    fn checkout_by_commit() {
        let local_repo = new_repo();

        // Checkout initial commit on `main`
        let (repo, path) = Repository::builder()
            .branch("main")
            .commit(local_repo.main_commits[0].to_string())
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert_eq!(path, local_repo.dir.path());
        assert!(repo.head_detached().unwrap());
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.main_commits[0]
        );

        // Checkout a commit on `other` (leaving the branch as `main`)
        let (repo, _) = Repository::builder()
            .branch("main")
            .commit(local_repo.other_commits[0].to_string())
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert!(repo.head_detached().unwrap());
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.other_commits[0]
        );

        // Switch from detached HEAD back to a branch
        let (repo, _) = Repository::builder()
            .branch("other")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert!(!repo.head_detached().unwrap());
        assert_eq!(repo.head().unwrap().shorthand().unwrap(), "other");
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.other_commits[1]
        );
    }

    #[test]
    fn unknown_commits_fail() {
        let local_repo = new_repo();

        let res = Repository::builder()
            .branch("main")
            .commit("0000000000000000000000000000000000000000")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout();
        assert!(res.is_err());
    }

    #[test]
    fn checkout_by_remote_branch() {
        let local_repo = new_repo();

        // A branch that only exists as `origin/remote-only`
        git2::Repository::open(local_repo.dir.path())
            .unwrap()
            .reference(
                "refs/remotes/origin/remote-only",
                local_repo.other_commits[0],
                false,
                "add remote-tracking branch",
            )
            .unwrap();

        // Falls back to `origin/<branch>`, detaching HEAD
        let (repo, _) = Repository::builder()
            .branch("remote-only")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert!(repo.head_detached().unwrap());
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.other_commits[0]
        );

        // Switch back to `main`
        let (repo, _) = Repository::builder()
            .branch("main")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert_eq!(repo.head().unwrap().shorthand().unwrap(), "main");

        // An explicit `origin/<branch>` is resolved as well
        let (repo, _) = Repository::builder()
            .branch("origin/remote-only")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert!(repo.head_detached().unwrap());
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.other_commits[0]
        );
    }

    #[test]
    fn uncommitted_changes_fail() {
        let local_repo = new_repo();
        let file = local_repo.dir.path().join("SPEC.md");
        std::fs::write(&file, "local edit").unwrap();

        // Switching to another branch is refused
        let res = Repository::builder()
            .branch("other")
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout();
        assert!(res.is_err());

        // Checking out another commit is refused
        let res = Repository::builder()
            .commit(local_repo.main_commits[0].to_string())
            .url("https://github.com/example/repo.git")
            .local_dir(local_repo.dir.path().to_path_buf())
            .build()
            .checkout();
        assert!(res.is_err());

        // The local edit and HEAD are left alone
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "local edit");
        let repo = git2::Repository::open(local_repo.dir.path()).unwrap();
        assert_eq!(repo.head().unwrap().shorthand().unwrap(), "main");
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            local_repo.main_commits[1]
        );
    }

    #[test]
    fn empty_dirs_are_cloned_into() {
        let remote_repo = new_repo();
        let local_dir = tempfile::tempdir().unwrap();

        let (repo, path) = Repository::builder()
            .commit(remote_repo.main_commits[0].to_string())
            .url(remote_repo.dir.path().to_str().unwrap())
            .local_dir(local_dir.path().to_path_buf())
            .build()
            .checkout()
            .unwrap();
        assert_eq!(path, local_dir.path());
        assert!(repo.head_detached().unwrap());
        assert_eq!(
            repo.head().unwrap().peel_to_commit().unwrap().id(),
            remote_repo.main_commits[0]
        );
    }

    #[test]
    fn non_repository_dirs_fail() {
        let remote_repo = new_repo();
        let local_dir = tempfile::tempdir().unwrap();
        std::fs::write(local_dir.path().join("file.txt"), "not a repository").unwrap();

        let res = Repository::builder()
            .commit(remote_repo.main_commits[0].to_string())
            .url(remote_repo.dir.path().to_str().unwrap())
            .local_dir(local_dir.path().to_path_buf())
            .build()
            .checkout();
        assert!(res.is_err());
    }
}
