import { faRotateRight } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Component, type ErrorInfo, type ReactNode } from 'react';
import Button from '@/elements/buttons/Button.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import { getExtTranslations } from '../translations.ts';

interface Props {
  children?: ReactNode;
  /** shown instead of the default notice (a broken tile, an icon); gets the way to try again */
  fallback?: ReactNode | ((retry: () => void) => ReactNode);
  /** a failed boundary tries again when this changes (the data it shows) */
  resetKey?: unknown;
}

interface State {
  error: Error | null;
}

/**
 * Keeps a rendering error inside one part of the extension: a page, a tab or a single tile shows a
 * notice (with "Try again") instead of the panel's full error screen. Player data, plugin messages
 * and files are outside our control, so every page and tab is wrapped in one.
 */
export default class ErrorBoundary extends Component<Props, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo) {
    console.error('Minecraft Server Manager: a part of the page failed to render', error, info.componentStack);
  }

  override componentDidUpdate(previous: Props) {
    if (this.state.error && previous.resetKey !== this.props.resetKey) this.setState({ error: null });
  }

  retry = () => this.setState({ error: null });

  override render() {
    if (!this.state.error) return this.props.children;
    const { fallback } = this.props;
    if (typeof fallback === 'function') return fallback(this.retry);
    if (fallback !== undefined) return fallback;
    const { t } = getExtTranslations();
    return (
      <Alert color='red' title={t('errors.renderTitle', {})}>
        <div className='mcm-render-error'>
          <span>{t('errors.renderText', {})}</span>
          <Button
            size='xs'
            variant='default'
            className='w-fit!'
            leftSection={<FontAwesomeIcon icon={faRotateRight} />}
            onClick={this.retry}
          >
            {t('errors.retry', {})}
          </Button>
        </div>
      </Alert>
    );
  }
}
