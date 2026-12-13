import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

interface OneDriveAccountStatus {
  signedIn: boolean;
  displayName: string | null;
  email: string | null;
  grantedScopes: string[];
  clientConfigured: boolean;
}

class OneDriveStore {
  signedIn = $state(false);
  displayName = $state<string | null>(null);
  email = $state<string | null>(null);
  grantedScopes = $state<string[]>([]);
  clientConfigured = $state(false);
  busy = $state(false);
  error = $state<string | null>(null);

  private initialized = false;
  private unlisten: UnlistenFn | null = null;

  private applyStatus(status: OneDriveAccountStatus | null | undefined) {
    if (!status) return;
    this.signedIn = status.signedIn;
    this.displayName = status.displayName;
    this.email = status.email;
    this.grantedScopes = status.grantedScopes;
    this.clientConfigured = status.clientConfigured;
  }

  async init(): Promise<void> {
    if (!this.initialized) {
      this.initialized = true;
      try {
        this.unlisten = await listen<OneDriveAccountStatus>("onedrive-state-changed", (event) => {
          this.applyStatus(event.payload);
        });
      } catch {
        // Event listener unavailable in non-Tauri test environments
      }
    }
    try {
      const status = await invoke<OneDriveAccountStatus>("onedrive_status");
      this.applyStatus(status);
    } catch (e) {
      console.error("Failed to load OneDrive status:", e);
    }
  }

  async signIn(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      const status = await invoke<OneDriveAccountStatus>("onedrive_sign_in");
      this.applyStatus(status);
    } catch (e) {
      this.error = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
    } finally {
      this.busy = false;
    }
  }

  async signOut(): Promise<void> {
    this.error = null;
    try {
      const status = await invoke<OneDriveAccountStatus>("onedrive_sign_out");
      this.applyStatus(status);
    } catch (e) {
      this.error = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
    }
  }

  destroy() {
    this.unlisten?.();
    this.unlisten = null;
    this.initialized = false;
  }
}

export const onedriveStore = new OneDriveStore();
