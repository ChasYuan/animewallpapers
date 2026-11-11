"""仅为已授权的1.0.11重发保存旧发行；由发行CI在构建通过后调用。"""
import json
import os
import subprocess
from pathlib import Path


def prepare(request, head, api):
    tag = 'v1.0.11'
    previous = '4db3c55e2ea09418949977622cc8988ab30cc80a'
    archive = 'v1.0.11-original-20261110'
    if (request.get('republish') is not True or request.get('publish') is not True
            or request.get('version') != '1.0.11' or request.get('tag') != tag
            or request.get('expected_previous_commit') != previous
            or request.get('archive_tag') != archive):
        raise ValueError('explicit_republish_request_required')
    if len(head) != 40 or any(c not in '0123456789abcdef' for c in head) or head == previous:
        raise ValueError('new_commit_required')
    if api('GET', '')['private'] is not True:
        raise ValueError('private_repository_required')
    # 只允许旧提交的后代；不覆盖无关标签或分支历史。
    if api('GET', f'/compare/{previous}...{head}')['status'] != 'ahead':
        raise ValueError('release_commit_must_descend_from_original')
    ref = api('GET', f'/git/ref/tags/{tag}')
    if ref['object']['type'] != 'commit' or ref['object']['sha'] not in (previous, head):
        raise ValueError('unexpected_release_tag')
    archived = api('GET', f'/releases/tags/{archive}', missing=True)
    current = api('GET', f'/releases/tags/{tag}', missing=True)
    expected = json.loads(Path('docs/validation/appimage-1.0.11-2026-11-10.json').read_text())['assets']
    identity = lambda rows: sorted((r['name'], r['size'], r['digest']) for r in rows)
    if archived is None:
        if ref['object']['sha'] != previous or not current or current['draft'] or current.get('immutable'):
            raise ValueError('original_release_not_archivable')
        if identity(current['assets']) != identity(expected):
            raise ValueError('original_release_assets_changed')
        backup = api('GET', f'/git/ref/tags/{archive}', missing=True)
        if backup is None:
            api('POST', '/git/refs', {'ref': f'refs/tags/{archive}', 'sha': previous})
        elif backup['object'] != ref['object']:
            raise ValueError('archive_tag_changed')
        archived = api('PATCH', f"/releases/{current['id']}", {
            'tag_name': archive, 'name': 'animewallpapers 1.0.11 (original 2026-11-10)', 'make_latest': 'false'})
        if archived['tag_name'] != archive or identity(archived['assets']) != identity(current['assets']):
            raise ValueError('archive_verification_failed')
        current = None
    backup = api('GET', f'/git/ref/tags/{archive}')
    if (backup['object']['sha'] != previous or archived['draft']
            or archived['tag_name'] != archive or identity(archived['assets']) != identity(expected)):
        raise ValueError('archive_not_preserved')
    if current:
        # 不覆盖已发布的新版本；失败后的同提交草稿可继续上传。
        if not current['draft'] or current['target_commitish'] != head:
            raise ValueError('unexpected_current_release')
    if ref['object']['sha'] == previous:
        # 再次核对标签，且使用非强制更新；原标签已单独归档。
        if api('GET', f'/git/ref/tags/{tag}')['object']['sha'] != previous:
            raise ValueError('release_tag_changed')
        api('PATCH', f'/git/refs/tags/{tag}', {'sha': head, 'force': False})
    if api('GET', f'/git/ref/tags/{tag}')['object']['sha'] != head:
        raise ValueError('release_tag_verification_failed')


def main():
    if os.environ['GITHUB_REPOSITORY'] != 'ChasYuan/animewallpaper':
        raise ValueError('unexpected_repository')

    def api(method, path, data=None, missing=False):
        command = ['gh', 'api', '--method', method, 'repos/ChasYuan/animewallpaper' + path]
        if data is not None:
            command += ['--input', '-']
        result = subprocess.run(command, input=json.dumps(data) if data is not None else None,
                                text=True, capture_output=True, check=False)
        if result.returncode:
            if missing and 'HTTP 404' in result.stderr:
                return None
            raise RuntimeError(f'GitHub API failed: {method} {path}: {result.stderr}')
        return json.loads(result.stdout)

    prepare(json.loads(Path('docs/releases/publish-1.0.11.json').read_text()),
            os.environ['GITHUB_SHA'], api)


if __name__ == '__main__':
    main()
