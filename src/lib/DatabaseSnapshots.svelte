<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { DatabaseSnapshot,DatabaseSnapshots,SnapshotRehearsal,SnapshotPreviewBackup,SnapshotPreviewRestore,RecoveryProfile,RecoveryProfiles } from './contracts';
  import { validSnapshot,validateSnapshots,snapshotError,validRehearsal,validPreviewBackup,validPreviewRestore,validRecoveryProfile,validateRecoveryProfiles } from './snapshots';
  import { text } from './text';
  import RecoverySelection from './RecoverySelection.svelte';
  let {onclose,recoveryOnly=false}:{onclose:()=>void;recoveryOnly?:boolean}=$props();
  let dialog:HTMLDialogElement;
  let items=$state<DatabaseSnapshot[]>([]), incomplete=$state(0),unreadable=$state(0);
  let busy=$state(false),error=$state(''),message=$state(''),verified=$state<DatabaseSnapshot|null>(null);
  let rehearsal=$state<SnapshotRehearsal|null>(null);
  let previewBackup=$state<SnapshotPreviewBackup|null>(null);
  let previewRestore=$state<SnapshotPreviewRestore|null>(null);
  let profiles=$state<RecoveryProfiles>({items:[],incompleteCount:0,unreadableCount:0}),verifiedProfile=$state('');
  let closed=false,revision=0;
  async function load() {
    if(closed||busy)return;
    const current=++revision;busy=true;error='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;verifiedProfile='';
    try {const result=await invoke<DatabaseSnapshots>('get_database_snapshots');validateSnapshots(result);
      if(closed||revision!==current)return;
      const recovered=await invoke<RecoveryProfiles>('get_recovery_profiles');validateRecoveryProfiles(recovered);
      if(!closed&&revision===current){items=result.items;incomplete=result.incompleteCount;unreadable=result.unreadableCount;profiles=recovered;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function create() {
    if(busy||closed||recoveryOnly)return;const current=++revision;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {const receipt=await invoke<DatabaseSnapshot>('create_database_snapshot');if(!validSnapshot(receipt))throw new Error('snapshot_contract');
      if(!closed&&revision===current)message=text.snapshotCreated;
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally {if(!closed&&revision===current){busy=false;const failure=error;await load();if(!closed&&failure)error=failure;}}
  }
  async function verify(item:DatabaseSnapshot) {
    if(busy||closed)return;const current=++revision;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {const receipt=await invoke<DatabaseSnapshot>('verify_database_snapshot',{id:item.id});
      if(!validSnapshot(receipt)||receipt.id!==item.id||receipt.sha256!==item.sha256||receipt.bytes!==item.bytes||receipt.schemaVersion!==item.schemaVersion)throw new Error('snapshot_contract');
      if(!closed&&revision===current){verified=receipt;message=text.snapshotVerified;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function openDirectory() {
    if(busy||closed)return;const current=++revision;busy=true;error='';message='';
    try {await invoke('open_database_snapshot_directory');if(!closed&&revision===current)message=text.downloadOpened;}
    catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function rehearse(item:DatabaseSnapshot) {
    if(busy||closed)return;const current=++revision;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {
      const result=await invoke<SnapshotRehearsal>('rehearse_database_snapshot',{id:item.id});
      if(!validRehearsal(result,item))throw new Error('snapshot_contract');
      if(!closed&&revision===current){rehearsal=result;message=text.snapshotRehearsed;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function backupPreviews(item:DatabaseSnapshot,create:boolean) {
    if(busy||closed||(create&&recoveryOnly))return;const current=++revision;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {
      const result=await invoke<SnapshotPreviewBackup>(create?'create_snapshot_preview_backup':'verify_snapshot_preview_backup',{id:item.id});
      if(!validPreviewBackup(result,item))throw new Error('snapshot_contract');
      if(!closed&&revision===current){previewBackup=result;message=text.snapshotBackupVerified;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function restorePreviews(item:DatabaseSnapshot) {
    if(busy||closed)return;const current=++revision;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {
      const result=await invoke<SnapshotPreviewRestore>('rehearse_snapshot_preview_backup',{id:item.id});
      if(!validPreviewRestore(result,item))throw new Error('snapshot_contract');
      if(!closed&&revision===current){previewRestore=result;message=text.snapshotPreviewRehearsed;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function createProfile(item:DatabaseSnapshot,includeImages=true) {
    if(busy||closed)return;const current=++revision;busy=true;error='';message='';verifiedProfile='';
    try {const result=await invoke<RecoveryProfile>(includeImages?'create_recovery_profile':'create_database_recovery_profile',{id:item.id});
      if(!validRecoveryProfile(result)||result.sourceId!==item.id||result.sourceSha256!==item.sha256||result.schemaVersion<item.schemaVersion||(result.includeImages??true)!==includeImages)throw new Error('recovery_profile_contract');
      if(!closed&&revision===current)message=text.recoveryCreated;
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;const failure=error;await load();if(!closed&&failure)error=failure;}}
  }
  async function verifyProfile(item:RecoveryProfile) {
    if(busy||closed)return;const current=++revision;busy=true;error='';message='';verifiedProfile='';
    try {const result=await invoke<RecoveryProfile>('verify_recovery_profile',{id:item.id});
      if(!validRecoveryProfile(result)||result.id!==item.id||result.databaseSha256!==item.databaseSha256||result.sourceSha256!==item.sourceSha256)throw new Error('recovery_profile_contract');
      if(!closed&&revision===current){verifiedProfile=item.id;message=text.recoveryVerified;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function launchProfile(item:RecoveryProfile) {
    if(busy||closed)return;const current=++revision;busy=true;error='';message='';verifiedProfile='';
    try {await invoke('launch_recovery_profile',{id:item.id});if(!closed&&revision===current)message=text.recoveryLaunched;}
    catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current)busy=false;}
  }
  onMount(()=>{dialog.showModal();void load();return()=>{closed=true;++revision;};});
</script>
<dialog bind:this={dialog} class="snapshot-panel" aria-labelledby="snapshot-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="snapshot-title">{text.snapshots}</h2><button data-action="close-snapshots" aria-label={text.close} onclick={()=>dialog.close()}>×</button></div>
  {#if recoveryOnly}<p class="notice">{text.startupRecoveryFiles}</p>{/if}
  <p class="notice">{text.snapshotHint}</p><p class="notice">{text.snapshotPrivacy}</p>
  <p class="notice">{text.snapshotRehearsalHint}</p>
  <p class="notice">{text.snapshotBackupHint}</p>
  <p class="notice">{text.snapshotPreviewRehearsalHint}</p>
  <div class="actions"><button data-action="create-snapshot" disabled={recoveryOnly||busy||items.length+incomplete+unreadable>=8} onclick={()=>{void create();}}>{text.snapshotCreate}</button><button data-action="refresh-snapshots" disabled={busy} onclick={()=>{message='';void load();}}>{text.refresh}</button><button data-action="open-snapshot-directory" disabled={busy||items.length+incomplete+unreadable===0} onclick={()=>{void openDirectory();}}>{text.snapshotOpenDirectory}</button></div>
  {#if busy}<p role="status">{text.snapshotWorking}</p>{/if}
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if message}<p role="status" data-status="snapshot-result">{message}</p>{/if}
  {#if incomplete||unreadable}<p class="notice" data-status="snapshot-unresolved">{text.snapshotIncomplete}：{incomplete} · {text.snapshotUnreadable}：{unreadable}</p>{/if}
  {#if !busy&&!error&&items.length===0}<p>{text.snapshotEmpty}</p>{/if}
  <ol>{#each items as item(item.id)}<li data-snapshot-id={item.id}><strong>{new Date(item.createdAt).toLocaleString()}</strong> · {item.bytes} B · {text.snapshotSchema} {item.schemaVersion}
    <p class="path">{item.path}</p><p class="notice">{verified?.id===item.id?text.snapshotVerified:text.snapshotNotVerified}</p>
    {#if verified?.id===item.id}
      {#if verified.summary}
        <dl data-status="snapshot-summary" data-snapshot-verified={item.id}>
          <dt>{text.localFavorite}</dt><dd data-count="localFavorites">{verified.summary.localFavorites}</dd>
          <dt>{text.searchHistory}</dt><dd>{verified.summary.searchHistory}</dd>
          <dt>{text.viewHistory}</dt><dd>{verified.summary.viewHistory}</dd>
          <dt>{text.savedSearches}</dt><dd>{verified.summary.savedSearches}</dd>
          <dt>{text.snapshotMirrorCount}</dt><dd>{verified.summary.mirrorRecords}</dd>
          <dt>{text.snapshotSyncCount}</dt><dd>{verified.summary.syncRecords}</dd>
          <dt>{text.snapshotDownloadCount}</dt><dd>{verified.summary.downloadRecords}</dd>
        </dl><p class="notice">{text.snapshotSummaryHint}</p>
      {:else}<p class="notice">{text.snapshotSummaryUnavailable}</p>{/if}
    {/if}
    {#if rehearsal?.id===item.id}
      <div data-status="snapshot-rehearsal" data-snapshot-rehearsed={item.id}>
        <p>{text.snapshotRehearsalVersion}：{rehearsal.sourceSchemaVersion} → {rehearsal.restoredSchemaVersion}</p>
        <p>{text.localFavorite}：<span data-count="localFavorites">{rehearsal.summary.localFavorites}</span> · {text.snapshotMirrorCount}：{rehearsal.summary.mirrorRecords} · {text.snapshotSyncCount}：{rehearsal.summary.syncRecords} · {text.snapshotDownloadCount}：{rehearsal.summary.downloadRecords}</p>
      </div>
    {/if}
    <button data-action="verify-snapshot" disabled={busy} onclick={()=>{void verify(item);}}>{text.snapshotVerify}</button>
    <button data-action="rehearse-snapshot" disabled={busy} onclick={()=>{void rehearse(item);}}>{text.snapshotRehearse}</button>
    <button data-action="backup-snapshot-previews" disabled={busy||recoveryOnly} onclick={()=>{void backupPreviews(item,true);}}>{text.snapshotBackupCreate}</button>
    <button data-action="verify-snapshot-previews" disabled={busy} onclick={()=>{void backupPreviews(item,false);}}>{text.snapshotBackupVerify}</button>
    <button data-action="rehearse-snapshot-previews" disabled={busy} onclick={()=>{void restorePreviews(item);}}>{text.snapshotPreviewRehearse}</button>
    <button data-action="create-recovery-profile" disabled={busy||profiles.items.length+profiles.incompleteCount+profiles.unreadableCount>=4} onclick={()=>{void createProfile(item);}}>{text.recoveryCreate}</button>
    <button data-action="create-database-recovery-profile" disabled={busy||profiles.items.length+profiles.incompleteCount+profiles.unreadableCount>=4} onclick={()=>{void createProfile(item,false);}}>{text.recoveryDatabaseCreate}</button>
    <p class="notice">{text.recoveryDatabaseHint}</p>
    {#if previewBackup?.id===item.id}<div data-status="snapshot-preview-backup" data-snapshot-backup={item.id}>
      <p>{text.snapshotBackupIncluded}：<span data-count="included">{previewBackup.includedCount}</span> · {text.snapshotBackupOmitted}：<span data-count="omitted">{previewBackup.omittedCount}</span> · {previewBackup.bytes} B</p><p class="path">{previewBackup.path}</p><p class="notice">{text.snapshotSummaryHint}</p>
    </div>{/if}
  {#if previewRestore?.id===item.id}<div data-status="snapshot-preview-restore" data-snapshot-restored={previewRestore.id}>
    <p>{text.snapshotPreviewRestored}：<span data-count="restored">{previewRestore.restoredCount}</span> · {text.snapshotBackupOmitted}：<span data-count="omitted">{previewRestore.omittedCount}</span> · {previewRestore.bytes} B</p><p class="notice">{text.snapshotPreviewRehearsalHint}</p>
  </div>{/if}
  </li>{/each}</ol>
  <RecoverySelection profiles={profiles.items} disabled={busy} />
  <h3>{text.recoveryProfiles}</h3><p class="notice">{text.recoveryHint}</p>
  {#if profiles.incompleteCount||profiles.unreadableCount}<p data-status="recovery-unresolved">{text.snapshotIncomplete}：{profiles.incompleteCount} · {text.snapshotUnreadable}：{profiles.unreadableCount}</p>{/if}
  <ol data-recovery-profiles>{#each profiles.items as profile(profile.id)}<li data-recovery-profile={profile.id}>
    <strong>{new Date(profile.createdAt).toLocaleString()}</strong><p class="notice">{text.recoverySource}：{profile.sourceId}</p>
    {#if profile.includeImages===false}<p class="notice" data-status="recovery-database-only">{text.recoveryDatabaseHint}</p>{/if}
    <p>{text.recoveryRestored}：{profile.restoredCount} · {text.snapshotBackupOmitted}：{profile.omittedCount} · {profile.imageBytes} B</p><p class="path">{profile.path}</p>
    <p class="notice" data-recovery-verified={verifiedProfile===profile.id}>{verifiedProfile===profile.id?text.recoveryVerified:text.recoveryNotVerified}</p>
    <button data-action="verify-recovery-profile" disabled={busy} onclick={()=>{void verifyProfile(profile);}}>{text.recoveryVerify}</button>
    <button data-action="launch-recovery-profile" disabled={busy} onclick={()=>{void launchProfile(profile);}}>{text.recoveryLaunch}</button>
  </li>{/each}</ol>
</dialog>
<style>.snapshot-panel{width:min(760px,calc(100vw - 32px));max-height:85vh;overflow:auto}.panel-heading,.actions{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}.path{overflow-wrap:anywhere;font-size:12px}li{margin-top:16px}dl{display:grid;grid-template-columns:1fr auto;gap:4px;font-size:13px}dd{margin:0}</style>
