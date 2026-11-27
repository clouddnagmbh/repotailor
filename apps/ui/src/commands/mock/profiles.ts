// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `ProfilesApi` (wave 1, strand E): no profiles. Writes are refused until the strand
// fills this in.

import { BackendError, type ProfilesApi } from "../backend";

const refuse = (what: string) => (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", `${what} is not available yet (wave 1, strand E)`));

export class MockProfiles implements ProfilesApi {
  list: ProfilesApi["list"] = async () => ({ profiles: [] });
  save: ProfilesApi["save"] = refuse("profiles_save");
  delete: ProfilesApi["delete"] = refuse("profiles_delete");
  setDefault: ProfilesApi["setDefault"] = refuse("profiles_set_default");
  assign: ProfilesApi["assign"] = refuse("profiles_assign");
  resolve: ProfilesApi["resolve"] = async () => ({ reason: "none" });
}
