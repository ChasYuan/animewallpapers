<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import Icon from './Icon.svelte';
  import { onMount } from 'svelte';
  import { invoke, supportsDesktopAction } from './desktop';
  import type { DatabaseSnapshot,DatabaseSnapshots,SnapshotRehearsal,SnapshotPreviewBackup,SnapshotPreviewRestore,RecoveryProfile,RecoveryProfiles } from './contracts';
  import { validSnapshot,validateSnapshots,snapshotError,validRehearsal,validPreviewBackup,validPreviewRestore,validRecoveryProfile,validateRecoveryProfiles,recoveryProfileManifest,sameRecoveryProfile,snapshotManifest } from './snapshots';
  import { text } from './text';
  import { revealPanelPage } from './panel-page';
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
  let snapshotsReady=$state(false),profilesReady=$state(false);
  let snapshotListError=$state(''),profileListError=$state('');
  // 两类发布结果分别核对，不能依据过期容量再次创建，也不阻断另一类操作。
  const snapshotCreateBlocked=$derived(busy||!snapshotsReady||!!snapshotListError||items.length+incomplete+unreadable>=8);
  const profileCreateBlocked=$derived(busy||!profilesReady||!!profileListError||profiles.items.length+profiles.incompleteCount+profiles.unreadableCount>=4);
  async function revealResult(origin:Element|null,current:number,selector='[data-status="snapshot-result"]') {
    const target=error?'[data-status="snapshot-operation-error"]':selector;
    await revealPanelPage(dialog,target,'[data-status="snapshot-summary"]',origin,()=>!closed&&!busy&&revision===current);
  }
  async function load() {
    if(closed||busy)return;
    const current=++revision;busy=true;error='';snapshotListError='';profileListError='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;verifiedProfile='';
    try {
      // 两类文件读取共用一个后台许可，保持串行，但分别提交结果与错误。
      try {
        const result=await invoke<DatabaseSnapshots>('get_database_snapshots');validateSnapshots(result);
        if(!closed&&revision===current){items=result.items;incomplete=result.incompleteCount;unreadable=result.unreadableCount;snapshotsReady=true;}
      } catch(cause){if(!closed&&revision===current)snapshotListError=snapshotError(cause);}
      if(closed||revision!==current)return;
      try {
        const recovered=await invoke<RecoveryProfiles>('get_recovery_profiles');validateRecoveryProfiles(recovered);
        if(!closed&&revision===current){profiles=recovered;profilesReady=true;}
      } catch(cause){if(!closed&&revision===current)profileListError=snapshotError(cause);}
    }
    finally{if(!closed&&revision===current)busy=false;}
  }
  async function create() {
    if(snapshotCreateBlocked||closed||recoveryOnly)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {const receipt=await invoke<DatabaseSnapshot>('create_database_snapshot');if(!validSnapshot(receipt))throw new Error('snapshot_contract');
      if(!closed&&revision===current)message=text.snapshotCreated;
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally {if(!closed&&revision===current){busy=false;const failure=error;await load();if(!closed&&failure)error=failure;await revealResult(origin,current+1,snapshotListError?'[data-status="snapshot-list-error"]':profileListError?'[data-status="snapshot-profiles-error"]':'[data-status="snapshot-result"]');}}
  }
  async function verify(item:DatabaseSnapshot) {
    if(busy||closed)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {const receipt=await invoke<DatabaseSnapshot>('verify_database_snapshot',{expected:snapshotManifest(item)});
      if(!validSnapshot(receipt)||receipt.id!==item.id||receipt.sha256!==item.sha256||receipt.bytes!==item.bytes||receipt.schemaVersion!==item.schemaVersion)throw new Error('snapshot_contract');
      if(!closed&&revision===current){verified=receipt;message=text.snapshotVerified;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;await revealResult(origin,current,verified?.summary?`[data-snapshot-verified="${item.id}"]`:'[data-status="snapshot-result"]');}}
  }
  async function openDirectory() {
    if(busy||closed)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';
    try {await invoke('open_database_snapshot_directory');if(!closed&&revision===current)message=text.downloadOpened;}
    catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;await revealResult(origin,current);}}
  }
  async function rehearse(item:DatabaseSnapshot) {
    if(busy||closed)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {
      const result=await invoke<SnapshotRehearsal>('rehearse_database_snapshot',{expected:snapshotManifest(item)});
      if(!validRehearsal(result,item))throw new Error('snapshot_contract');
      if(!closed&&revision===current){rehearsal=result;message=text.snapshotRehearsed;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;await revealResult(origin,current,`[data-snapshot-rehearsed="${item.id}"]`);}}
  }
  async function backupPreviews(item:DatabaseSnapshot,create:boolean) {
    if(busy||closed||(create&&recoveryOnly))return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {
      const result=await invoke<SnapshotPreviewBackup>(create?'create_snapshot_preview_backup':'verify_snapshot_preview_backup',{expected:snapshotManifest(item)});
      if(!validPreviewBackup(result,item))throw new Error('snapshot_contract');
      if(!closed&&revision===current){previewBackup=result;message=text.snapshotBackupVerified;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;await revealResult(origin,current,`[data-snapshot-backup="${item.id}"]`);}}
  }
  async function restorePreviews(item:DatabaseSnapshot) {
    if(busy||closed)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verified=null;rehearsal=null;previewBackup=null;previewRestore=null;
    try {
      const result=await invoke<SnapshotPreviewRestore>('rehearse_snapshot_preview_backup',{expected:snapshotManifest(item)});
      if(!validPreviewRestore(result,item))throw new Error('snapshot_contract');
      if(!closed&&revision===current){previewRestore=result;message=text.snapshotPreviewRehearsed;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;await revealResult(origin,current,`[data-snapshot-restored="${item.id}"]`);}}
  }
  async function createProfile(item:DatabaseSnapshot,includeImages=true) {
    if(profileCreateBlocked||closed)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verifiedProfile='';
    try {const result=await invoke<RecoveryProfile>(includeImages?'create_recovery_profile':'create_database_recovery_profile',{expected:snapshotManifest(item)});
      if(!validRecoveryProfile(result)||result.sourceId!==item.id||result.sourceSha256!==item.sha256||result.schemaVersion<item.schemaVersion||(result.includeImages??true)!==includeImages)throw new Error('recovery_profile_contract');
      if(!closed&&revision===current)message=text.recoveryCreated;
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;const failure=error;await load();if(!closed&&failure)error=failure;await revealResult(origin,current+1,profileListError?'[data-status="snapshot-profiles-error"]':snapshotListError?'[data-status="snapshot-list-error"]':'[data-status="snapshot-result"]');}}
  }
  async function verifyProfile(item:RecoveryProfile) {
    if(busy||closed)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verifiedProfile='';
    try {const result=await invoke<RecoveryProfile>('verify_recovery_profile',{expected:recoveryProfileManifest(item)});
      if(!sameRecoveryProfile(result,item))throw new Error('recovery_profile_contract');
      if(!closed&&revision===current){verifiedProfile=item.id;message=text.recoveryVerified;}
    }catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;await revealResult(origin,current,`[data-recovery-profile="${item.id}"] [data-recovery-verified="true"]`);}}
  }
  async function launchProfile(item:RecoveryProfile) {
    if(busy||closed)return;const current=++revision,origin=document.activeElement;busy=true;error='';message='';verifiedProfile='';
    try {await invoke('launch_recovery_profile',{expected:recoveryProfileManifest(item)});if(!closed&&revision===current)message=text.recoveryLaunched;}
    catch(cause){if(!closed&&revision===current)error=snapshotError(cause);}
    finally{if(!closed&&revision===current){busy=false;await revealResult(origin,current);}}
  }
  onMount(()=>{dialog.showModal();void load();return()=>{closed=true;++revision;};});
</script>
<dialog bind:this={dialog} class="snapshot-panel" aria-labelledby="snapshot-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="snapshot-title" title={text.snapshotPrivacy}>{text.snapshots}</h2><button class="circle-button" data-action="close-snapshots" aria-label={text.close} title={text.close} onclick={()=>dialog.close()}><Icon name="close" size={18} /></button></div>
  {#if recoveryOnly}<p class="notice">{text.startupRecoveryFiles}</p>{/if}
  <div class="actions"><button class="primary-button" title={text.snapshotHint} data-action="create-snapshot" disabled={recoveryOnly||snapshotCreateBlocked} onclick={()=>{void create();}}>{text.snapshotCreate}</button><button data-action="refresh-snapshots" disabled={busy} onclick={()=>{message='';void load();}}>{text.refresh}</button><button data-action="open-snapshot-directory" disabled={busy||!supportsDesktopAction('open_database_snapshot_directory')||items.length+incomplete+unreadable===0} title={supportsDesktopAction('open_database_snapshot_directory')?text.snapshotOpenDirectory:text.desktopActionPending} onclick={()=>{void openDirectory();}}>{text.snapshotOpenDirectory}</button></div>
  {#if busy}<p role="status"><StatusTone label={text.snapshotWorking} /></p>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="snapshot-operation-error">{error}</p>{/if}
  {#if snapshotListError}<p role="alert" tabindex="-1" class="error" data-status="snapshot-list-error">{text.snapshotListReadFailed} {snapshotListError}</p>{/if}
  {#if snapshotListError&&snapshotsReady}<p class="notice">{text.backupListStale}</p>{/if}
  {#if message}<p role="status" tabindex="-1" data-status="snapshot-result"><StatusTone showLabel kind="info" label={message} /></p>{/if}
  {#if incomplete||unreadable}<p class="notice" data-status="snapshot-unresolved">{text.snapshotIncomplete}：{incomplete} · {text.snapshotUnreadable}：{unreadable}</p>{/if}
  {#if snapshotsReady&&!busy&&!snapshotListError&&items.length===0}<p class="panel-empty" data-status="snapshot-list-empty">{text.snapshotEmpty}</p>{/if}
  <ol>{#each items as item(item.id)}<li data-snapshot-id={item.id}><strong>{new Date(item.createdAt).toLocaleString()}</strong> · {item.bytes} B · {text.snapshotSchema} {item.schemaVersion}
    <p class="path">{item.path}</p><p class="notice">{verified?.id===item.id?text.snapshotVerified:text.snapshotNotVerified}</p>
    {#if verified?.id===item.id}
      {#if verified.summary}
        <dl tabindex="-1" data-status="snapshot-summary" data-snapshot-verified={item.id}>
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
      <div tabindex="-1" data-status="snapshot-rehearsal" data-snapshot-rehearsed={item.id}>
        <p>{text.snapshotRehearsalVersion}：{rehearsal.sourceSchemaVersion} → {rehearsal.restoredSchemaVersion}</p>
        <p>{text.localFavorite}：<span data-count="localFavorites">{rehearsal.summary.localFavorites}</span> · {text.snapshotMirrorCount}：{rehearsal.summary.mirrorRecords} · {text.snapshotSyncCount}：{rehearsal.summary.syncRecords} · {text.snapshotDownloadCount}：{rehearsal.summary.downloadRecords}</p>
      </div>
    {/if}
    <div class="actions">
    <button data-action="verify-snapshot" disabled={busy} onclick={()=>{void verify(item);}}>{text.snapshotVerify}</button>
    <button title={text.snapshotRehearsalHint} data-action="rehearse-snapshot" disabled={busy} onclick={()=>{void rehearse(item);}}>{text.snapshotRehearse}</button>
    <button title={text.snapshotBackupHint} data-action="backup-snapshot-previews" disabled={busy||recoveryOnly} onclick={()=>{void backupPreviews(item,true);}}>{text.snapshotBackupCreate}</button>
    <button data-action="verify-snapshot-previews" disabled={busy} onclick={()=>{void backupPreviews(item,false);}}>{text.snapshotBackupVerify}</button>
    <button title={text.snapshotPreviewRehearsalHint} data-action="rehearse-snapshot-previews" disabled={busy} onclick={()=>{void restorePreviews(item);}}>{text.snapshotPreviewRehearse}</button>
    </div>
    <div class="actions profile-actions">
    <button data-action="create-recovery-profile" disabled={profileCreateBlocked} onclick={()=>{void createProfile(item);}}>{text.recoveryCreate}</button>
    <button title={text.recoveryDatabaseHint} data-action="create-database-recovery-profile" disabled={profileCreateBlocked} onclick={()=>{void createProfile(item,false);}}>{text.recoveryDatabaseCreate}</button>
    </div>
    {#if previewBackup?.id===item.id}<div tabindex="-1" data-status="snapshot-preview-backup" data-snapshot-backup={item.id}>
      <p>{text.snapshotBackupIncluded}：<span data-count="included">{previewBackup.includedCount}</span> · {text.snapshotBackupOmitted}：<span data-count="omitted">{previewBackup.omittedCount}</span> · {previewBackup.bytes} B</p><p class="path">{previewBackup.path}</p><p class="notice">{text.snapshotSummaryHint}</p>
    </div>{/if}
  {#if previewRestore?.id===item.id}<div tabindex="-1" data-status="snapshot-preview-restore" data-snapshot-restored={previewRestore.id}>
    <p>{text.snapshotPreviewRestored}：<span data-count="restored">{previewRestore.restoredCount}</span> · {text.snapshotBackupOmitted}：<span data-count="omitted">{previewRestore.omittedCount}</span> · {previewRestore.bytes} B</p><p class="notice">{text.snapshotPreviewRehearsalHint}</p>
  </div>{/if}
  </li>{/each}</ol>
  {#if profileListError}<p role="alert" tabindex="-1" class="error" data-status="snapshot-profiles-error">{text.profileListReadFailed} {profileListError}</p>{/if}
  {#if profileListError&&profilesReady}<p class="notice">{text.backupListStale}</p>{/if}
  {#if supportsDesktopAction('get_recovery_selection')}<RecoverySelection profiles={profiles.items} disabled={busy} />{:else}<p class="notice">{text.desktopRecoveryPending}</p>{/if}
  {#if !supportsDesktopAction('launch_recovery_profile')}<p class="notice">{text.desktopRecoveryWindowPending}</p>{/if}
  <h3 title={text.recoveryHint}>{text.recoveryProfiles}</h3>
  {#if profiles.incompleteCount||profiles.unreadableCount}<p data-status="recovery-unresolved">{text.snapshotIncomplete}：{profiles.incompleteCount} · {text.snapshotUnreadable}：{profiles.unreadableCount}</p>{/if}
  <ol data-recovery-profiles>{#each profiles.items as profile(profile.id)}<li data-recovery-profile={profile.id}>
    <strong>{new Date(profile.createdAt).toLocaleString()}</strong><p class="notice">{text.recoverySource}：{profile.sourceId}</p>
    {#if profile.includeImages===false}<p class="notice" data-status="recovery-database-only">{text.recoveryDatabaseHint}</p>{/if}
    <p>{text.recoveryRestored}：{profile.restoredCount} · {text.snapshotBackupOmitted}：{profile.omittedCount} · {profile.imageBytes} B</p><p class="path">{profile.path}</p>
    <p tabindex="-1" class="notice" data-recovery-verified={verifiedProfile===profile.id}>{verifiedProfile===profile.id?text.recoveryVerified:text.recoveryNotVerified}</p>
    <div class="actions">
    <button data-action="verify-recovery-profile" disabled={busy} onclick={()=>{void verifyProfile(profile);}}>{text.recoveryVerify}</button>
    <button data-action="launch-recovery-profile" title={supportsDesktopAction('launch_recovery_profile')?text.recoveryLaunch:text.desktopActionPending} disabled={busy||!supportsDesktopAction('launch_recovery_profile')} onclick={()=>{void launchProfile(profile);}}>{text.recoveryLaunch}</button>
    </div>
  </li>{/each}</ol>
</dialog>
<style>
  .snapshot-panel { width: min(760px, calc(100vw - 32px)); max-height: 85dvh; overflow: auto; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .path { overflow-wrap: anywhere; font-size: 12px; color: var(--muted); }
  ol { list-style: none; padding: 0; }
  li { padding-block: 16px; border-bottom: 1px solid var(--border); }
  li p { margin-block: 6px; }
  li .actions { margin-top: 12px; }
  .profile-actions { padding-top: 10px; border-top: 1px solid var(--border); }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 4px 10px; font-size: 13px; }
  dd { margin: 0; font-variant-numeric: tabular-nums; }
</style>
