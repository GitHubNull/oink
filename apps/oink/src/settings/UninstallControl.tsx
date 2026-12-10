import { useRef, useState } from 'react';
import { Button, Checkbox, Dialog, Icon } from 'oink-ui';
import type { DialogProps } from 'oink-ui';
import { shell } from '../api/client';
import { tr } from '../i18n';
import type { Platform } from '../window/DesktopWindow';

function failureText(step: unknown, platform: Platform): string {
    if (typeof step === 'object' && step !== null && 'step' in step && step.step === 'microphone_plugin') {
        if ('kind' in step && step.kind === 'cancelled') return tr('虚拟麦克风未移除，应用尚未移入废纸篓，可重试');
        const detail = 'detail' in step && typeof step.detail === 'string' ? step.detail : '';
        return tr('移除 Oink 虚拟麦克风失败。应用尚未移入废纸篓，可重试。原因：{0}', detail);
    }
    if (platform === 'linux') {
        switch (step) {
            case 'installed_app': return tr('请从软件包安装的 Oink 打开卸载功能。');
            case 'autostart': return tr('关闭登录项失败。Oink 尚未退出，可重试。');
            case 'integrations': return tr('移除文件管理器集成失败。Oink 尚未退出，可重试。');
            case 'stop_backend': return tr('停止 Oink 后台失败。Oink 尚未退出，可重试。');
            case 'remove_data': return tr('删除 Oink 数据失败。Oink 已停止，可重试。');
            default: return tr('清理失败。Oink 尚未退出，可重试。');
        }
    }
    switch (step) {
        case 'installed_app': return tr('请从 /Applications 中已安装的 Oink 打开卸载功能。');
        case 'leave_group': return tr('退出设备组失败。应用尚未移入废纸篓。');
        case 'stop_backend': return tr('停止 Oink 后台失败。应用尚未移入废纸篓。');
        case 'remove_domains': return tr('移除文件共享域失败。Oink 已停止，应用尚未移入废纸篓。请重试或重新打开 Oink。');
        case 'microphone_plugin': return tr('虚拟麦克风未移除，应用尚未移入废纸篓，可重试');
        case 'login_item': return tr('注销登录项失败。应用尚未移入废纸篓。');
        default: return tr('启动卸载收尾进程失败。应用尚未移入废纸篓。');
    }
}

export function UninstallControl({ platform }: { platform: Platform }) {
    const root = useRef<HTMLSpanElement>(null);
    const [open, setOpen] = useState(false);
    const [pending, setPending] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [clean, setClean] = useState(true);
    const confirm = async () => {
        if (pending) return;
        setPending(true); setError(null);
        try {
            if (platform === 'linux') {
                await shell.uninstall();
            } else {
                await shell.uninstall({
                    title: tr('卸载 Oink'), failure: tr('卸载过程中以下步骤未完成：'), done: tr('完成'),
                    processes: tr('停止 Oink 进程'), privacy: tr('重置 Oink 隐私权限'),
                    data: tr('删除 Oink 数据（受系统保护的容器可能保留）'), trash: tr('将 Oink 移入废纸篓'),
                });
            }
        } catch (step) { setError(failureText(step, platform)); setPending(false); }
    };
    if (platform === 'linux') {
        return <span ref={root}>
            <Button size="sm" variant="danger" onClick={() => { setError(null); setOpen(true); }}>{tr('卸载 Oink')}</Button>
            <Dialog {...({ contained: true } as Partial<DialogProps>)} open={open} container={root.current?.closest<HTMLElement>('.win') ?? null}
                onOpenChange={value => { if (!pending) setOpen(value); }} size={440} title={tr('卸载 Oink')}
                description={tr('Linux 的安装文件由包管理器持有，Oink 自身不请求管理员权限。')}
                actions={clean
                    ? <><Button disabled={pending} onClick={() => setOpen(false)}>{tr('取消')}</Button><Button variant="danger" loading={pending} disabled={pending} onClick={() => { void confirm(); }}>{tr('清理并退出')}</Button></>
                    : <Button onClick={() => setOpen(false)}>{tr('关闭')}</Button>}>
                <p>{tr('要彻底卸载，请在终端中执行以下命令：')}</p>
                <p>
                    <code>sudo dpkg -r oink</code>{' '}
                    <Button size="sm" variant="ghost" onClick={() => { void navigator.clipboard.writeText('sudo dpkg -r oink'); }}><Icon name="copy"/>{tr('复制')}</Button>
                </p>
                <p>{tr('若曾开启「登录前可用」，请改用 sudo dpkg --purge oink，以同时清除机器级身份（/var/lib/oink）。')}</p>
                <Checkbox checked={clean} onChange={setClean}>{tr('同时清除我的配置与数据（登录项、文件管理器集成、缓存与日志）')}</Checkbox>
                {clean && <p>{tr('点击「清理并退出」后 Oink 会完成清理并自动退出，然后再执行上面的命令。')}</p>}
                {pending && <p role="status">{tr('正在清理 Oink 的配置与数据…')}</p>}
                {error && <p role="alert">{error}</p>}
            </Dialog>
        </span>;
    }
    return <span ref={root}>
        <Button size="sm" variant="danger" onClick={() => { setError(null); setOpen(true); }}>{tr('卸载 Oink')}</Button>
        <Dialog {...({ contained: true } as Partial<DialogProps>)} open={open} container={root.current?.closest<HTMLElement>('.win') ?? null}
            onOpenChange={value => { if (!pending) setOpen(value); }} size={440} title={tr('要卸载 Oink 吗？')}
            description={tr('这会移除已安装的 Oink 虚拟麦克风（需要管理员授权，会短暂中断声音和通话），停止 Oink、退出设备组，移除文件共享域和其中的全部文件、登录项、所有 Oink 数据、缓存、日志及隐私权限，并将 Oink 移入废纸篓。受系统保护的容器可能保留。此操作无法撤销。')}
            actions={<><Button disabled={pending} onClick={() => setOpen(false)}>{tr('取消')}</Button><Button variant="danger" loading={pending} disabled={pending} onClick={() => { void confirm(); }}>{tr('卸载 Oink')}</Button></>}>
            {pending && <p role="status">{tr('正在准备卸载 Oink；若已安装虚拟麦克风，将先请求管理员授权并移除。')}</p>}
            {error && <p role="alert">{error}</p>}
        </Dialog>
    </span>;
}
