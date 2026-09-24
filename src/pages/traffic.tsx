import '@/assets/styles/traffic.scss'
import AppsRounded from '@mui/icons-material/AppsRounded'
import ArrowDownward from '@mui/icons-material/ArrowDownward'
import BarChartOutlined from '@mui/icons-material/BarChartOutlined'
import CheckCircle from '@mui/icons-material/CheckCircle'
import DnsRounded from '@mui/icons-material/DnsRounded'
import ExpandLess from '@mui/icons-material/ExpandLess'
import ExpandMore from '@mui/icons-material/ExpandMore'
import InfoOutlined from '@mui/icons-material/InfoOutlined'
import LinkOutlined from '@mui/icons-material/LinkOutlined'
import MoreHoriz from '@mui/icons-material/MoreHoriz'
import SearchRounded from '@mui/icons-material/SearchRounded'
import SendRounded from '@mui/icons-material/SendRounded'
import TuneRounded from '@mui/icons-material/TuneRounded'
import {
  Alert,
  Box,
  Button,
  ButtonBase,
  Checkbox,
  Chip,
  CircularProgress,
  Collapse,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Menu,
  MenuItem,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  IconButton,
  InputAdornment,
  TableSortLabel,
  Typography,
} from '@mui/material'
import { useTheme } from '@mui/material/styles'
import { Fragment, useEffect, useMemo, useState } from 'react'
import useSWR from 'swr'

import { BaseErrorBoundary } from '@/components/base'
import {
  evidenceLabel,
  getTrafficReport,
  getTrafficStatus,
  getTrafficAppIcon,
  trafficOutlets,
  setTrafficGroup,
  trafficBytes,
  trafficLabel,
  trafficRange,
  type TrafficUsage,
} from '@/services/traffic'

const total = (rows: TrafficUsage[]) =>
  rows.reduce((n, r) => n + r.upload + r.download, 0)
const dateText = (time: number) => new Date(time).toLocaleString()
const hiddenCardsKey = 'traffic.hidden-outlets.v1'
const canHide = (id: string) => id !== 'all' && id !== 'direct'
const readHiddenCards = (): string[] => {
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(hiddenCardsKey) ?? '[]',
    )
    return Array.isArray(saved)
      ? saved.filter(
          (id): id is string => typeof id === 'string' && canHide(id),
        )
      : []
  } catch {
    return []
  }
}
const inputDate = (date: Date) => {
  const offset = date.getTimezoneOffset() * 60000
  return new Date(date.getTime() - offset).toISOString().slice(0, 16)
}

function AppIcon({ name, rows }: { name: string; rows: TrafficUsage[] }) {
  const paths = [...new Set(rows.map((r) => r.path).filter(Boolean))]
    .sort((a, b) => {
      const primary = (path: string) =>
        /(?:^|[\\/])(?:ChatGPT|Steam|EpicGamesLauncher)\.exe$/i.test(path)
          ? 0
          : 1
      return primary(a) - primary(b) || a.localeCompare(b)
    })
    .slice(0, 8)
  const { data } = useSWR(
    paths.length ? ['traffic-app-icon', ...paths] : null,
    () => getTrafficAppIcon(paths),
    {
      revalidateOnFocus: false,
      revalidateOnReconnect: false,
      dedupingInterval: 60000,
      shouldRetryOnError: false,
    },
  )
  return (
    <span
      className="traffic-app-icon"
      aria-hidden="true"
      title={data ? `${name} · 程序图标` : `${name} · 无可读取的程序图标`}
    >
      {data ? <img src={data} alt="" /> : <AppsRounded />}
    </span>
  )
}

export default function TrafficPage() {
  const theme = useTheme()
  const [statusOpen, setStatusOpen] = useState(false)
  const [detail, setDetail] = useState<{
    name: string
    rows: TrafficUsage[]
  } | null>(null)
  const [sort, setSort] = useState<'upload' | 'download' | 'total'>('total')
  const [ascending, setAscending] = useState(false)
  const [clock, setClock] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => setClock(Date.now()), 3000)
    return () => clearInterval(timer)
  }, [])
  const [period, setPeriod] = useState('today')
  const [from, setFrom] = useState(() =>
    inputDate(new Date(Date.now() - 86400000)),
  )
  const [to, setTo] = useState(() => inputDate(new Date()))
  const [outlet, setOutlet] = useState('all')
  const [expanded, setExpanded] = useState<string | null>(null)
  const [more, setMore] = useState(false)
  const [hiddenCards, setHiddenCards] = useState(readHiddenCards)
  const [displayOpen, setDisplayOpen] = useState(false)
  const [displayError, setDisplayError] = useState('')
  const [cardMenu, setCardMenu] = useState<{
    id: string
    name: string
    x: number
    y: number
  } | null>(null)
  const [rules, setRules] = useState(false)
  const [selected, setSelected] = useState<string[]>([])
  const [groupName, setGroupName] = useState('')
  const [preview, setPreview] = useState(false)
  const [saving, setSaving] = useState(false)
  const [actionError, setActionError] = useState('')
  const [query, setQuery] = useState('')
  const [undo, setUndo] = useState<Record<string, string | null> | null>(null)
  const [rangeStart, rangeEnd] = trafficRange(period, clock, from, to)
  const valid =
    Number.isFinite(rangeStart) &&
    Number.isFinite(rangeEnd) &&
    rangeStart < rangeEnd
  const { data: recorderStatus } = useSWR('traffic-status', getTrafficStatus, {
    refreshInterval: 3000,
    dedupingInterval: 2000,
  })
  const { data, error, isLoading, isValidating, mutate } = useSWR(
    valid
      ? [
          'traffic-history',
          period,
          period === 'custom' ? from : period === 'today' ? rangeStart : null,
          period === 'custom' ? to : null,
        ]
      : null,
    async () => {
      const [start, end] = trafficRange(period, Date.now(), from, to)
      return getTrafficReport(Math.floor(start / 1000), Math.ceil(end / 1000))
    },
    {
      refreshInterval: period === 'custom' && rangeEnd <= clock ? 0 : 10000,
      dedupingInterval: 10000,
      keepPreviousData: false,
    },
  )
  const rows = useMemo(() => data?.rows ?? [], [data])
  const grouped = useMemo(() => {
    const groups = new Map<string, TrafficUsage[]>()
    for (const r of rows) {
      const key = data?.groups[r.app] || r.default_group || r.app
      const group = groups.get(key)
      if (group) group.push(r)
      else groups.set(key, [r])
    }
    return [...groups]
      .map(([name, all]) => ({
        name,
        all,
        visible: all.filter((r) => outlet === 'all' || r.outlet === outlet),
      }))
      .filter(
        (g) =>
          g.visible.length &&
          `${g.name} ${g.all.map((r) => `${r.process} ${r.host}`).join(' ')}`
            .toLowerCase()
            .includes(query.toLowerCase()),
      )
      .sort((a, b) => {
        const value = (items: TrafficUsage[]) =>
          sort === 'total'
            ? total(items)
            : items.reduce((n, r) => n + r[sort], 0)
        return (value(a.visible) - value(b.visible)) * (ascending ? 1 : -1)
      })
  }, [rows, data?.groups, outlet, query, sort, ascending])
  const cards = useMemo(() => {
    const choices = new Map<string, string>(
      (data?.outlets ?? []).map(([id, name]) => [
        id,
        id.startsWith('profile:') && !data?.active_outlets.includes(id)
          ? `${name}（历史）`
          : name,
      ]),
    )
    for (const r of rows)
      if (!choices.has(r.outlet)) choices.set(r.outlet, r.outlet_name)
    choices.set('direct', '直连')
    const items = [...choices]
      .filter(
        ([id]) =>
          id !== 'direct' &&
          (id !== 'unknown-proxy' || rows.some((r) => r.outlet === id)),
      )
      .map(([id, name]) => ({
        id,
        name,
        bytes: total(rows.filter((r) => r.outlet === id)),
      }))
      .sort((a, b) => b.bytes - a.bytes)
    return [
      { id: 'all', name: '全部流量', bytes: total(rows) },
      ...items,
      {
        id: 'direct',
        name: '直连',
        bytes: total(rows.filter((r) => r.outlet === 'direct')),
      },
    ]
  }, [data?.outlets, data?.active_outlets, rows])
  const visibleCards = cards.filter((c) => !hiddenCards.includes(c.id))
  const shownCards = visibleCards.filter(
    (c, i) => more || i < 3 || c.id === 'direct' || c.id === outlet,
  )
  const selectedName = cards.find((c) => c.id === outlet)?.name ?? '全部流量'
  const apps = [...new Set(rows.map((r) => r.app))].sort()
  const status = recorderStatus
  const stale =
    !status || !!status.error || clock / 1000 - status.last_sample > 10
  const recordingLabel =
    !status || !status.last_sample
      ? '准备记录'
      : stale
        ? '暂未记录'
        : '正在记录'
  const setCardHidden = (id: string, hidden: boolean) => {
    if (!canHide(id)) return
    const next = hidden
      ? [...new Set([...hiddenCards, id])]
      : hiddenCards.filter((key) => key !== id)
    try {
      localStorage.setItem(hiddenCardsKey, JSON.stringify(next))
      setHiddenCards(next)
      setDisplayError('')
      if (hidden && outlet === id) setOutlet('all')
      if (!hidden) setMore(true)
      setCardMenu(null)
    } catch {
      setDisplayError('显示设置未能保存，请重试。')
    }
  }
  const changeGroup = async (name: string | null) => {
    setSaving(true)
    setActionError('')
    try {
      const previous = Object.fromEntries(
        selected.map((a) => [a, data?.groups[a] ?? null]),
      )
      await setTrafficGroup(selected, name)
      setUndo(previous)
      setPreview(false)
      setSelected([])
      setGroupName('')
      await mutate()
    } catch (e) {
      setActionError(String(e))
    } finally {
      setSaving(false)
    }
  }
  const undoGroup = async () => {
    if (!undo) return
    setSaving(true)
    setActionError('')
    try {
      for (const [app, name] of Object.entries(undo))
        await setTrafficGroup([app], name)
      setUndo(null)
      await mutate()
    } catch (e) {
      setActionError(String(e))
    } finally {
      setSaving(false)
    }
  }

  const chooseSort = (key: 'upload' | 'download' | 'total') => {
    setAscending(sort === key ? !ascending : false)
    setSort(key)
  }
  const numeric = (items: TrafficUsage[], key: 'upload' | 'download') =>
    trafficBytes(items.reduce((n, r) => n + r[key], 0))
  const rangeLabel = !valid
    ? '请选择有效的起止时间'
    : period === 'today'
      ? '今天 00:00 至今'
      : period === 'custom'
        ? `${dateText(rangeStart)} — ${dateText(rangeEnd)}`
        : `过去 ${period} 天 · 截至现在`

  return (
    <BaseErrorBoundary>
      <Box
        className={`traffic-page ${theme.palette.mode === 'dark' ? 'traffic-dark' : ''}`}
      >
        <div className="traffic-content">
          <header className="traffic-heading" data-tauri-drag-region="true">
            <div>
              <h1>流量</h1>
              <p>按软件查看流量与去向。</p>
            </div>
            <Button
              className={`traffic-status ${stale ? 'is-warning' : ''}`}
              onClick={() => setStatusOpen(true)}
              aria-label="记录状态详情"
            >
              <span className="traffic-status-dot" />
              {recordingLabel}
              <InfoOutlined />
            </Button>
          </header>
          <div className="traffic-toolbar">
            <div className="traffic-periods" role="group" aria-label="时间范围">
              {[
                ['today', '今天'],
                ['1', '1 天'],
                ['3', '3 天'],
                ['7', '7 天'],
                ['30', '30 天'],
                ['custom', '自定义'],
              ].map(([v, label]) => (
                <ButtonBase
                  key={v}
                  className={period === v ? 'is-active' : ''}
                  aria-pressed={period === v}
                  onClick={() => setPeriod(v)}
                >
                  {label}
                </ButtonBase>
              ))}
            </div>
            <div className="traffic-tools">
              <Button
                variant="outlined"
                startIcon={<TuneRounded />}
                onClick={() => setRules(true)}
              >
                分组规则
              </Button>
            </div>
          </div>
          {period === 'custom' && (
            <Stack direction="row" sx={{ gap: 2, flexWrap: 'wrap', mt: 2 }}>
              <TextField
                size="small"
                label="开始时间"
                type="datetime-local"
                value={from}
                onChange={(e) => setFrom(e.target.value)}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                size="small"
                label="结束时间"
                type="datetime-local"
                value={to}
                onChange={(e) => setTo(e.target.value)}
                slotProps={{ inputLabel: { shrink: true } }}
              />
            </Stack>
          )}
          <p className="traffic-range">{rangeLabel}</p>
          {error && (
            <Alert severity="error" sx={{ mb: 2 }}>
              无法读取历史：{String(error)}
            </Alert>
          )}
          {status?.error && (
            <Alert severity="warning" sx={{ mb: 2 }}>
              记录器暂不可用：{status.error}。历史数据仍可查看。
            </Alert>
          )}
          <div className="traffic-cards">
            {shownCards.map((c, i) => (
              <ButtonBase
                key={c.id}
                className={`traffic-card ${outlet === c.id ? 'is-selected' : ''} ${c.id === 'direct' ? 'is-direct' : ''}`}
                onClick={() => setOutlet(c.id)}
                onContextMenu={(e) => {
                  if (!canHide(c.id)) return
                  e.preventDefault()
                  setCardMenu({
                    id: c.id,
                    name: c.name,
                    x: e.clientX,
                    y: e.clientY,
                  })
                }}
                onKeyDown={(e) => {
                  if (
                    !canHide(c.id) ||
                    !(
                      e.key === 'ContextMenu' ||
                      (e.shiftKey && e.key === 'F10')
                    )
                  )
                    return
                  e.preventDefault()
                  const rect = e.currentTarget.getBoundingClientRect()
                  setCardMenu({
                    id: c.id,
                    name: c.name,
                    x: rect.left + 16,
                    y: rect.bottom - 8,
                  })
                }}
                title={canHide(c.id) ? '点击筛选，右键隐藏卡片' : undefined}
                aria-label={c.name}
                aria-pressed={outlet === c.id}
              >
                <span className="traffic-card-icon">
                  {c.id === 'all' ? (
                    <BarChartOutlined />
                  ) : c.id === 'direct' ? (
                    <LinkOutlined />
                  ) : i === 1 ? (
                    <SendRounded />
                  ) : (
                    <DnsRounded />
                  )}
                </span>
                <span className="traffic-card-copy">
                  <span className="traffic-card-label" title={c.name}>
                    {c.name}
                  </span>
                  <strong>{data ? trafficBytes(c.bytes) : '—'}</strong>
                </span>
                {outlet === c.id && (
                  <CheckCircle className="traffic-card-check" />
                )}
              </ButtonBase>
            ))}
          </div>
          <div className="traffic-more">
            <Button
              size="small"
              onClick={() => setDisplayOpen(true)}
              aria-label="管理显示"
            >
              管理显示
              {hiddenCards.length > 0 ? `（已隐藏 ${hiddenCards.length}）` : ''}
            </Button>
            {visibleCards.length > 4 && (
              <Button
                size="small"
                endIcon={more ? <ExpandLess /> : <ExpandMore />}
                onClick={() => setMore(!more)}
              >
                {more ? '收起订阅' : '更多订阅'}
              </Button>
            )}
          </div>
          {displayError && (
            <Alert severity="error" sx={{ mb: 2 }}>
              {displayError}
            </Alert>
          )}
          <Paper elevation={0} className="traffic-table-panel">
            <div className="traffic-filterbar">
              <div className="traffic-filter">
                <span>当前筛选：</span>
                <span className="traffic-filter-tag">{selectedName}</span>
                {outlet !== 'all' && (
                  <Button
                    variant="outlined"
                    size="small"
                    onClick={() => setOutlet('all')}
                  >
                    查看全部
                  </Button>
                )}
              </div>
              <div className="traffic-table-tools">
                <span className="traffic-group-count">
                  {!data ? (
                    isLoading ? (
                      '正在加载统计…'
                    ) : (
                      '统计尚未加载'
                    )
                  ) : (
                    <>
                      {grouped.length} 个软件 ·{' '}
                      {trafficBytes(total(grouped.flatMap((g) => g.visible)))}
                      {isValidating && ' · 更新中'}
                    </>
                  )}
                </span>
                <TextField
                  size="small"
                  placeholder="搜索软件或域名"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  slotProps={{
                    htmlInput: { 'aria-label': '搜索软件或域名' },
                    input: {
                      startAdornment: (
                        <InputAdornment position="start">
                          <SearchRounded fontSize="small" />
                        </InputAdornment>
                      ),
                    },
                  }}
                />
              </div>
            </div>
            <TableContainer>
              <Table className="traffic-table" aria-label="软件流量排行榜">
                <colgroup>
                  <col style={{ width: '49%' }} />
                  <col style={{ width: '16%' }} />
                  <col style={{ width: '16%' }} />
                  <col style={{ width: '19%' }} />
                </colgroup>
                <TableHead>
                  <TableRow>
                    <TableCell>软件来源</TableCell>
                    {(['upload', 'download', 'total'] as const).map((key) => (
                      <TableCell align="right" key={key}>
                        <TableSortLabel
                          active={sort === key}
                          direction={ascending ? 'asc' : 'desc'}
                          onClick={() => chooseSort(key)}
                          IconComponent={ArrowDownward}
                        >
                          {key === 'upload'
                            ? '上传'
                            : key === 'download'
                              ? '下载'
                              : outlet === 'all'
                                ? '合计'
                                : selectedName + '用量'}
                        </TableSortLabel>
                      </TableCell>
                    ))}
                  </TableRow>
                </TableHead>
                <TableBody>
                  {grouped.map((g) => {
                    const count = new Set(
                      g.all.map((r) => r.process || 'unknown'),
                    ).size
                    return (
                      <Fragment key={g.name}>
                        <TableRow
                          className={`traffic-app-row ${expanded === g.name ? 'is-expanded' : ''}`}
                          hover
                        >
                          <TableCell>
                            <ButtonBase
                              className="traffic-app-button"
                              onClick={() =>
                                setExpanded(expanded === g.name ? null : g.name)
                              }
                              aria-label={trafficLabel(g.name)}
                              aria-expanded={expanded === g.name}
                            >
                              <ExpandMore
                                className={`traffic-chevron ${expanded === g.name ? 'is-open' : ''}`}
                              />
                              <AppIcon name={g.name} rows={g.all} />
                              <span className="traffic-app-name">
                                {trafficLabel(g.name)}
                              </span>
                              <span className="traffic-process-count">
                                {count > 1 ? '自动合并 · ' : ''}
                                {count} 个进程
                              </span>
                            </ButtonBase>
                          </TableCell>
                          <TableCell align="right">
                            {numeric(g.visible, 'upload')}
                          </TableCell>
                          <TableCell align="right">
                            {numeric(g.visible, 'download')}
                          </TableCell>
                          <TableCell align="right" className="traffic-total">
                            {trafficBytes(total(g.visible))}
                          </TableCell>
                        </TableRow>
                        <TableRow className="traffic-collapse-row">
                          <TableCell colSpan={4}>
                            <Collapse in={expanded === g.name} unmountOnExit>
                              <div className="traffic-activities">
                                {trafficOutlets(g.visible).map((a) => (
                                  <div className="traffic-activity" key={a.key}>
                                    <div className="traffic-activity-description">
                                      <div className="traffic-activity-copy">
                                        <strong>
                                          {a.first.outlet === 'direct'
                                            ? '直连'
                                            : a.first.outlet_name}
                                        </strong>
                                        <span
                                          title={[
                                            ...new Set(
                                              a.items.map((r) => r.process),
                                            ),
                                          ].join(', ')}
                                        >
                                          {[
                                            ...new Set(
                                              a.items.map(
                                                (r) => r.process || '进程未知',
                                              ),
                                            ),
                                          ].join(', ')}
                                        </span>
                                      </div>
                                    </div>
                                    <span className="traffic-number">
                                      {numeric(a.items, 'upload')}
                                    </span>
                                    <span className="traffic-number">
                                      {numeric(a.items, 'download')}
                                    </span>
                                    <span className="traffic-number traffic-activity-total">
                                      {trafficBytes(total(a.items))}
                                      <IconButton
                                        size="small"
                                        aria-label={`查看${a.first.outlet === 'direct' ? '直连' : a.first.outlet_name}连接明细`}
                                        onClick={() =>
                                          setDetail({
                                            name: `${trafficLabel(g.name)} · ${a.first.outlet === 'direct' ? '直连' : a.first.outlet_name}`,
                                            rows: a.items,
                                          })
                                        }
                                      >
                                        <MoreHoriz />
                                      </IconButton>
                                    </span>
                                  </div>
                                ))}
                                {g.all.length > g.visible.length && (
                                  <div className="traffic-excluded">
                                    <InfoOutlined />
                                    {g.all.length - g.visible.length}{' '}
                                    项其他出口活动已被筛选排除。
                                  </div>
                                )}
                              </div>
                            </Collapse>
                          </TableCell>
                        </TableRow>
                      </Fragment>
                    )
                  })}
                </TableBody>
              </Table>
            </TableContainer>
            {!grouped.length && (
              <Box sx={{ p: 5, textAlign: 'center' }}>
                {isLoading ? (
                  <Stack spacing={2} sx={{ alignItems: 'center' }}>
                    <CircularProgress size={24} />
                    <Typography color="text.secondary">
                      正在加载所选时间的统计…
                    </Typography>
                  </Stack>
                ) : (
                  <Typography color="text.secondary">
                    {!data
                      ? '等待记录器数据'
                      : !rows.length
                        ? '此时间范围尚无观测流量'
                        : '当前筛选下没有记录'}
                  </Typography>
                )}
              </Box>
            )}
          </Paper>
          <footer className="traffic-footer">
            <InfoOutlined />
            本机观测数据，不等同于订阅账单。
          </footer>
        </div>
        <Menu
          open={!!cardMenu}
          onClose={() => setCardMenu(null)}
          anchorReference="anchorPosition"
          anchorPosition={
            cardMenu ? { top: cardMenu.y, left: cardMenu.x } : undefined
          }
        >
          <MenuItem
            onClick={() => {
              if (cardMenu) setCardHidden(cardMenu.id, true)
            }}
          >
            隐藏此卡片
          </MenuItem>
          <MenuItem
            onClick={() => {
              setCardMenu(null)
              setDisplayOpen(true)
            }}
          >
            管理显示…
          </MenuItem>
        </Menu>
        <Dialog
          className="traffic-dialog"
          open={displayOpen}
          onClose={() => setDisplayOpen(false)}
          maxWidth="sm"
          fullWidth
        >
          <DialogTitle>管理订阅显示</DialogTitle>
          <DialogContent dividers>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
              隐藏仅收起顶部卡片，历史记录和全部流量仍保留。全部流量与直连始终显示。
            </Typography>
            {cards
              .filter((c) => canHide(c.id))
              .map((c) => {
                const hidden = hiddenCards.includes(c.id)
                return (
                  <Stack
                    key={c.id}
                    direction="row"
                    sx={{
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 2,
                      py: 1.5,
                      borderBottom: '1px solid',
                      borderColor: 'divider',
                    }}
                  >
                    <Box sx={{ minWidth: 0 }}>
                      <Typography sx={{ overflowWrap: 'anywhere' }}>
                        {c.name}
                      </Typography>
                      <Typography variant="caption" color="text.secondary">
                        {hidden ? '已隐藏' : '正在显示'} ·{' '}
                        {trafficBytes(c.bytes)}
                      </Typography>
                    </Box>
                    <Button
                      sx={{ flexShrink: 0 }}
                      onClick={() => setCardHidden(c.id, !hidden)}
                      aria-label={`${hidden ? '恢复显示' : '隐藏'} ${c.name}`}
                    >
                      {hidden ? '恢复显示' : '隐藏'}
                    </Button>
                  </Stack>
                )
              })}
            {cards.filter((c) => canHide(c.id)).length === 0 && (
              <Typography color="text.secondary">暂无订阅卡片</Typography>
            )}
            {displayError && (
              <Alert severity="error" sx={{ mt: 2 }}>
                {displayError}
              </Alert>
            )}
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setDisplayOpen(false)}>完成</Button>
          </DialogActions>
        </Dialog>
        <Dialog
          className="traffic-dialog"
          open={statusOpen}
          onClose={() => setStatusOpen(false)}
          maxWidth="sm"
          fullWidth
        >
          <DialogTitle>记录状态</DialogTitle>
          <DialogContent dividers>
            <Typography sx={{ mb: 2 }}>
              数据保存在本机，退出 Clash 后停止记录。
            </Typography>
            <Typography variant="body2" color="text.secondary">
              最早记录：
              {status ? dateText(status.started * 1000) : '等待首次采样'}
              <br />
              最近记录：
              {status?.last_sample
                ? dateText(status.last_sample * 1000)
                : '等待首次采样'}
            </Typography>
            <Typography variant="body2" color="text.secondary" sx={{ mt: 2 }}>
              仅包含启用记录后的流量；活跃连接约每秒采样，按分钟汇总。短连接及连接关闭前的尾部可能漏采，初次启动与中断后的首次快照仅建立基线。
            </Typography>
            {!!data?.gaps.length && (
              <Box sx={{ mt: 2 }}>
                <Typography>
                  所选范围有 {data.gaps.length} 段未记录时段
                </Typography>
                <Typography variant="body2" color="text.secondary">
                  缺失时段不代表用量为零。
                </Typography>
                {data.gaps.map(([start, end]) => (
                  <Typography
                    variant="body2"
                    sx={{ mt: 1 }}
                    key={`${start}-${end}`}
                  >
                    {dateText(start * 1000)} — {dateText(end * 1000)}
                  </Typography>
                ))}
              </Box>
            )}
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setStatusOpen(false)}>关闭</Button>
          </DialogActions>
        </Dialog>
        <Dialog
          className="traffic-dialog"
          open={!!detail}
          onClose={() => setDetail(null)}
          maxWidth="md"
          fullWidth
        >
          <DialogTitle>{detail?.name}</DialogTitle>
          <DialogContent dividers>
            {detail?.rows.map((r) => (
              <Box
                key={JSON.stringify(r)}
                sx={{
                  py: 1.5,
                  borderBottom: '1px solid',
                  borderColor: 'divider',
                  overflowWrap: 'anywhere',
                }}
              >
                <Typography sx={{ fontWeight: 600 }}>
                  {r.host || '目标域名未知'}
                  <Chip size="small" label={r.outlet_name} sx={{ ml: 1 }} />
                </Typography>
                <Typography variant="body2" color="text.secondary">
                  {r.process || '进程未知'} · {r.inlet}
                  <br />
                  {r.path}
                  <br />
                  {evidenceLabel(r.evidence)} · {r.chain}
                </Typography>
                <Typography variant="body2" sx={{ mt: 1 }}>
                  上传 {trafficBytes(r.upload)} · 下载{' '}
                  {trafficBytes(r.download)} · 合计{' '}
                  {trafficBytes(r.upload + r.download)}
                </Typography>
              </Box>
            ))}
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setDetail(null)}>关闭</Button>
          </DialogActions>
        </Dialog>
        <Dialog
          className="traffic-dialog"
          open={rules}
          onClose={() => {
            if (!saving) setRules(false)
          }}
          maxWidth="sm"
          fullWidth
        >
          <DialogTitle>分组规则</DialogTitle>
          <DialogContent dividers>
            <Alert severity="info">
              Steam
              等应用的主程序与专属辅助进程按名称和安装路径归并；独立游戏不并入
              Steam。ChatGPT、Codex 及其专属进程默认合并为
              OpenAI。浏览器流量保留在浏览器下，软件展开后仅按直连和订阅汇总。
            </Alert>
            <Typography sx={{ mt: 2 }}>自定义分组</Typography>
            <Typography variant="body2" color="text.secondary">
              选择当前时间范围内的软件。修改会重新归类全部已保存历史及今后的记录，不改变出口或原始计量。
            </Typography>
            <Stack>
              {apps.map((app) => (
                <FormControlLabel
                  key={app}
                  label={`${trafficLabel(app)}${data?.groups[app] ? ` → ${data.groups[app]}` : ''}`}
                  control={
                    <Checkbox
                      disabled={saving}
                      checked={selected.includes(app)}
                      onChange={(_, checked) => {
                        setSelected(
                          checked
                            ? [...selected, app]
                            : selected.filter((a) => a !== app),
                        )
                        setPreview(false)
                      }}
                    />
                  }
                />
              ))}
            </Stack>
            <TextField
              fullWidth
              label="分组名称"
              value={groupName}
              onChange={(e) => {
                setGroupName(e.target.value)
                setPreview(false)
              }}
              sx={{ mt: 1 }}
            />
            {preview && (
              <Alert severity="info" sx={{ mt: 2 }}>
                {selected.map(trafficLabel).join(' + ')} → {groupName.trim()}
                <br />
                当前时间范围涉及{' '}
                {trafficBytes(
                  total(rows.filter((r) => selected.includes(r.app))),
                )}
                ，总用量不变。作用于全部已保存历史与后续记录。
              </Alert>
            )}
            {actionError && (
              <Alert severity="error" sx={{ mt: 2 }}>
                {actionError}
              </Alert>
            )}
          </DialogContent>
          <DialogActions sx={{ flexWrap: 'wrap' }}>
            {undo && (
              <Button disabled={saving} onClick={undoGroup}>
                撤销上次修改
              </Button>
            )}
            <Button
              disabled={saving || !selected.length}
              onClick={() => changeGroup(null)}
            >
              恢复默认归属
            </Button>
            <Button
              disabled={saving || !selected.length || !groupName.trim()}
              variant="contained"
              onClick={() =>
                preview ? changeGroup(groupName.trim()) : setPreview(true)
              }
            >
              {preview ? '确认合并' : '预览合并'}
            </Button>
            <Button disabled={saving} onClick={() => setRules(false)}>
              关闭
            </Button>
          </DialogActions>
        </Dialog>
      </Box>
    </BaseErrorBoundary>
  )
}
