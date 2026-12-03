crate::newtype! {
    pub struct HostPath,
    validate = |s| {
        if s.is_empty() {
            Err("must not be empty".to_owned())
        } else if s.contains('\0') {
            Err("must not contain NUL".to_owned())
        } else {
            Ok(())
        }
    }
}
