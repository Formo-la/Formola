use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};
use uuid::Uuid;

const ORIGIN: &str = "[remote \"origin\"]\n url = https://github.com/org/project.git\n";
struct Lab {
    _dir: tempfile::TempDir,
    profile: Profile,
    folder: PathBuf,
    ws: Workspace,
    binding: Binding,
}

impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let folder = root.join("project \"$HOME\" ; (copy)");
        fs::create_dir_all(folder.join(".git/objects")).unwrap();
        fs::write(folder.join(".git/config"), ORIGIN).unwrap();
        fs::write(folder.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let ws = Workspace::create(&root.join("workspace"), "Synthetic").unwrap();
        let binding = Binding {
            generation: Uuid::new_v4().to_string(),
            account: 17,
            repository: 55,
            owner: "org".into(),
            name: "project".into(),
            private: true,
            base: "main".into(),
            workspace: ws.workspace().into(),
            device: ws.device().into(),
            posting_device: None,
            installation: 2,
            review_on_open: true,
            done_on_merge: true,
        };
        Self {
            _dir: dir,
            profile: Profile::open(&root).unwrap(),
            folder,
            ws,
            binding,
        }
    }
    fn configure(&mut self) -> Result<()> {
        self.profile.configure(
            &mut self.ws,
            &self.binding,
            &self.folder,
            Editor::Probe,
            |_| true,
        )
    }
}

#[test]
fn folder_is_the_only_literal_argument_and_setup_never_approves_launch() {
    let mut lab = Lab::new();
    let profile = &lab.profile;
    assert_eq!(
        profile
            .launch(&mut lab.ws, &lab.binding, |_| panic!())
            .unwrap_err(),
        Error::Unavailable
    );
    assert_eq!(
        profile.configure(
            &mut lab.ws,
            &lab.binding,
            &lab.folder,
            Editor::Probe,
            |_| false
        ),
        Err(Error::Cancelled)
    );
    lab.configure().unwrap();
    let profile = Profile::open(&lab.profile.directory).unwrap();
    assert_eq!(
        profile
            .launch(&mut lab.ws, &lab.binding, |_| false)
            .unwrap_err(),
        Error::Cancelled
    );
    let selected =
        Selection::inspect(&mut lab.ws, &lab.binding, &lab.folder, Editor::Probe).unwrap();
    let cmd = selected.command();
    assert_eq!(cmd.get_program(), "/usr/bin/true");
    assert_eq!(cmd.get_args().collect::<Vec<_>>(), [lab.folder.as_os_str()]);
    assert_eq!(cmd.get_envs().count(), 0);
    let before = lab.ws.generation().unwrap();
    let mut child = profile
        .launch(&mut lab.ws, &lab.binding, |r| {
            assert_eq!(r.binding.repository, 55);
            assert_eq!(r.sha256.len(), 64);
            assert_eq!(r.folder, lab.folder);
            assert_eq!(r.executable, Path::new("/usr/bin/true"));
            true
        })
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(lab.ws.generation().unwrap(), before);
    assert_eq!(
        fs::read_to_string(lab.folder.join(".git/HEAD")).unwrap(),
        "ref: refs/heads/main\n"
    );
    profile.forget(&lab.ws).unwrap();
    assert_eq!(
        profile
            .launch(&mut lab.ws, &lab.binding, |_| panic!())
            .unwrap_err(),
        Error::Unavailable
    );
}

#[test]
fn wrong_ambiguous_or_indirect_repository_is_refused() {
    let mut lab = Lab::new();
    let config = lab.folder.join(".git/config");
    for data in [
        ORIGIN.replace("org/project", "org/fork"),
        ORIGIN.replace("github.com", "github.com.example.invalid"),
        format!("{ORIGIN}url = git@github.com:org/project.git\n"),
        format!("{ORIGIN}pushurl = https://example.invalid/\n"),
        format!("{ORIGIN}[include]\npath = external\n"),
        format!("{ORIGIN}[includeIf \"gitdir:other\"]\npath = external\n"),
        format!("{ORIGIN}[url \"https://example.invalid/\"]\ninsteadOf = https://github.com/\n"),
        format!("{ORIGIN}[core]\nworktree = elsewhere\n"),
    ] {
        fs::write(&config, data).unwrap();
        assert_eq!(lab.configure(), Err(Error::Denied));
    }
    fs::write(
        &config,
        ORIGIN.replace("https://github.com/", "git@github.com:"),
    )
    .unwrap();
    lab.configure().unwrap();
    let alias = lab.profile.directory.join("alias");
    symlink(&lab.folder, &alias).unwrap();
    assert_eq!(
        lab.profile.configure(
            &mut lab.ws,
            &lab.binding,
            &alias,
            Editor::Probe,
            |_| panic!()
        ),
        Err(Error::Denied)
    );
    let renamed = config.with_extension("old");
    fs::rename(&config, &renamed).unwrap();
    symlink(&renamed, &config).unwrap();
    assert_eq!(lab.configure(), Err(Error::Denied));
}

#[test]
fn immutable_binding_and_post_review_checks_fence_substitution() {
    let mut lab = Lab::new();
    lab.configure().unwrap();
    let profile = &lab.profile;
    let mut other = lab.binding.clone();
    other.repository += 1;
    assert_eq!(
        profile
            .launch(&mut lab.ws, &other, |_| panic!())
            .unwrap_err(),
        Error::Stale
    );
    other = lab.binding.clone();
    other.device = Uuid::new_v4().to_string();
    assert_eq!(
        profile
            .launch(&mut lab.ws, &other, |_| panic!())
            .unwrap_err(),
        Error::Denied
    );
    other = lab.binding.clone();
    other.generation = Uuid::new_v4().to_string();
    assert_eq!(
        profile
            .launch(&mut lab.ws, &other, |_| panic!())
            .unwrap_err(),
        Error::Stale
    );
    assert_eq!(
        profile
            .launch(&mut lab.ws, &lab.binding, |review| {
                fs::write(
                    review.folder.join(".git/config"),
                    ORIGIN.replace("org/project", "other/project"),
                )
                .unwrap();
                true
            })
            .unwrap_err(),
        Error::Denied
    );
    fs::write(lab.folder.join(".git/config"), ORIGIN).unwrap();
    assert_eq!(
        profile
            .launch(&mut lab.ws, &lab.binding, |_| {
                profile
                    .db
                    .execute("UPDATE editors SET executable='/unapproved'", [])
                    .unwrap();
                true
            })
            .unwrap_err(),
        Error::Stale
    );
    assert_eq!(
        profile
            .launch(&mut lab.ws, &lab.binding, |_| panic!())
            .unwrap_err(),
        Error::Denied
    );
    assert_eq!(
        fingerprint(&profile.directory.join("missing")).unwrap_err(),
        Error::Unavailable
    );
}

#[test]
fn replacement_checkout_and_private_profile_alias_fail_closed() {
    let mut lab = Lab::new();
    lab.configure().unwrap();
    fs::rename(&lab.folder, lab.folder.with_extension("old")).unwrap();
    fs::create_dir_all(lab.folder.join(".git/objects")).unwrap();
    fs::write(lab.folder.join(".git/config"), ORIGIN).unwrap();
    fs::write(lab.folder.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    assert_eq!(
        lab.profile
            .launch(&mut lab.ws, &lab.binding, |_| panic!())
            .unwrap_err(),
        Error::Stale
    );
    let private = lab.profile.directory.join("github-editor-v1.sqlite");
    let shared = lab.folder.join("shared");
    fs::hard_link(&private, &shared).unwrap();
    assert!(matches!(
        Profile::open(&lab.profile.directory),
        Err(Error::Denied)
    ));
}

#[test]
fn launcher_scripts_never_count_as_native_editors() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("launcher");
    fs::write(&file, b"#!not-a-program\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(fingerprint(&file), Err(Error::Denied));
}
