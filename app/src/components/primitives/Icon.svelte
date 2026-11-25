<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    BookOpen,
    Check,
    CheckCircle2,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Copy,
    Download,
    Eye,
    EyeOff,
    FileText,
    Folder,
    FolderOpen,
    FolderPlus,
    Gamepad2,
    GripVertical,
    HelpCircle,
    Home,
    Info,
    Keyboard,
    Layers,
    LayoutGrid,
    List,
    Loader2,
    Lock,
    Maximize2,
    Minimize2,
    MoreHorizontal,
    PanelLeft,
    Pause,
    Pencil,
    Play,
    Plus,
    RefreshCw,
    RotateCcw,
    Search,
    Settings,
    SlidersHorizontal,
    Sparkles,
    Trash2,
    Upload,
    Volume2,
    VolumeX,
    Bell,
    BellOff,
    Database,
    HardDrive,
    ExternalLink,
    X,
    Flag,
    Compass,
    ZoomIn,
    ZoomOut,
  } from 'lucide-svelte';

  export type IconName =
    | 'alert-circle'
    | 'alert-triangle'
    | 'arrow-left'
    | 'arrow-right'
    | 'arrow-up'
    | 'arrow-down'
    | 'bell'
    | 'bell-off'
    | 'book-open'
    | 'check'
    | 'check-circle'
    | 'chevron-down'
    | 'chevron-left'
    | 'chevron-right'
    | 'chevron-up'
    | 'compass'
    | 'copy'
    | 'database'
    | 'download'
    | 'external-link'
    | 'eye'
    | 'eye-off'
    | 'file-text'
    | 'flag'
    | 'folder'
    | 'folder-open'
    | 'folder-plus'
    | 'gamepad'
    | 'grip'
    | 'hard-drive'
    | 'help-circle'
    | 'home'
    | 'info'
    | 'keyboard'
    | 'layers'
    | 'layout-grid'
    | 'list'
    | 'loader'
    | 'lock'
    | 'maximize'
    | 'minimize'
    | 'more-horizontal'
    | 'panel-left'
    | 'pause'
    | 'pencil'
    | 'play'
    | 'plus'
    | 'refresh'
    | 'rotate-ccw'
    | 'search'
    | 'settings'
    | 'sliders'
    | 'sparkles'
    | 'trash'
    | 'upload'
    | 'volume'
    | 'volume-x'
    | 'x'
    | 'zoom-in'
    | 'zoom-out';

  interface Props {
    name: IconName;
    size?: 14 | 16 | 18 | 20 | 24 | 28;
    strokeWidth?: number;
    class?: string;
  }

  let { name, size = 18, strokeWidth = 1.65, class: className = '' }: Props = $props();

  const ICONS = {
    'alert-circle': AlertCircle,
    'alert-triangle': AlertTriangle,
    'arrow-left': ArrowLeft,
    'arrow-right': ArrowRight,
    'arrow-up': ArrowUp,
    'arrow-down': ArrowDown,
    bell: Bell,
    'bell-off': BellOff,
    'book-open': BookOpen,
    check: Check,
    'check-circle': CheckCircle2,
    'chevron-down': ChevronDown,
    'chevron-left': ChevronLeft,
    'chevron-right': ChevronRight,
    'chevron-up': ChevronUp,
    compass: Compass,
    copy: Copy,
    database: Database,
    download: Download,
    'external-link': ExternalLink,
    eye: Eye,
    'eye-off': EyeOff,
    'file-text': FileText,
    flag: Flag,
    folder: Folder,
    'folder-open': FolderOpen,
    'folder-plus': FolderPlus,
    gamepad: Gamepad2,
    grip: GripVertical,
    'hard-drive': HardDrive,
    'help-circle': HelpCircle,
    home: Home,
    info: Info,
    keyboard: Keyboard,
    layers: Layers,
    'layout-grid': LayoutGrid,
    list: List,
    loader: Loader2,
    lock: Lock,
    maximize: Maximize2,
    minimize: Minimize2,
    'more-horizontal': MoreHorizontal,
    'panel-left': PanelLeft,
    pause: Pause,
    pencil: Pencil,
    play: Play,
    plus: Plus,
    refresh: RefreshCw,
    'rotate-ccw': RotateCcw,
    search: Search,
    settings: Settings,
    sliders: SlidersHorizontal,
    sparkles: Sparkles,
    trash: Trash2,
    upload: Upload,
    volume: Volume2,
    'volume-x': VolumeX,
    x: X,
    'zoom-in': ZoomIn,
    'zoom-out': ZoomOut,
  };

  const Component = $derived(ICONS[name]);
</script>

<Component {size} {strokeWidth} class={className} aria-hidden="true" />
