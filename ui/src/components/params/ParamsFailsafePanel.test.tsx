import { beforeEach, describe, expect, it } from 'vitest'
import { render, screen } from '@testing-library/react'
import i18n from '@/i18n'
import { useParamsStore } from '@/store/params'
import { ParamsFailsafePanel } from './ParamsFailsafePanel'

describe('ParamsFailsafePanel — no fake confirmation', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
  })

  it('with no parameters it says unknown, never "all safe"', () => {
    useParamsStore.setState({ params: [], failsafeIssues: [], pullStatus: { status: 'idle' } })
    render(<ParamsFailsafePanel />)
    expect(screen.getByTestId('failsafe-unknown')).toBeInTheDocument()
    expect(screen.queryByText(/güvenli ve yapılandırılmış/)).not.toBeInTheDocument()
  })

  it('while pulling it says unknown', () => {
    useParamsStore.setState({
      params: [{ name: 'FS_THR_ENABLE', value: 1 } as never],
      failsafeIssues: [],
      pullStatus: { status: 'pulling', received: 10, total: 1434 },
    })
    render(<ParamsFailsafePanel />)
    expect(screen.getByTestId('failsafe-unknown')).toBeInTheDocument()
  })
})
