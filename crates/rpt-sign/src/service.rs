// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The settings page's commands (`rpt_app::signing::SigningService`): what can sign on this
//! machine, the secret keys of `gpg`, the allowed signers. Everything is read from the user's
//! global Git configuration and the files it names; nothing here writes the Git configuration.

use rpt_app::AppError;
use rpt_app::signing::{AllowedSigner, GpgInfo, GpgKey, SigningCapabilities, SigningService};

use crate::allowed::AllowedSigners;
use crate::{SignEnv, gpg};

/// [`SigningService`] over a [`SignEnv`].
#[derive(Debug, Clone)]
pub struct Service {
    env: SignEnv,
}

impl Service {
    pub fn new(env: SignEnv) -> Self {
        Self { env }
    }

    fn config(&self) -> impl Fn(&str) -> Option<String> + '_ {
        |key: &str| (self.env.global)(key)
    }

    fn file(&self) -> AllowedSigners {
        AllowedSigners::new(
            self.env
                .allowed_signers_file(&self.config(), &self.env.home),
        )
    }
}

impl SigningService for Service {
    fn capabilities(&self) -> Result<SigningCapabilities, AppError> {
        let gpg = gpg::find(&self.env, &self.config()).and_then(|program| {
            let version = gpg::version(&self.env, &program)?;
            Some(GpgInfo {
                program: program.display().to_string(),
                version,
            })
        });
        Ok(SigningCapabilities {
            gpg,
            allowed_signers_file: self.file().path.display().to_string(),
        })
    }

    fn gpg_keys(&self) -> Result<Vec<GpgKey>, AppError> {
        match gpg::find(&self.env, &self.config()) {
            Some(program) => Ok(gpg::secret_keys(&self.env, &program)?),
            None => Ok(Vec::new()),
        }
    }

    fn allowed_signers(&self) -> Result<Vec<AllowedSigner>, AppError> {
        self.file().list()
    }

    fn allow_signer(&self, signer: &AllowedSigner) -> Result<Vec<AllowedSigner>, AppError> {
        self.file().allow(signer)
    }

    fn remove_signer(
        &self,
        principal: &str,
        public_key: &str,
    ) -> Result<Vec<AllowedSigner>, AppError> {
        self.file().remove(principal, public_key)
    }
}
