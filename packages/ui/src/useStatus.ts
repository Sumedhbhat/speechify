import { useEffect, useReducer, useState } from "react"
import { connect } from "./bridge.ts"
import { initial, next } from "./status.ts"

export const useStatus = () => {
  const [status, dispatch] = useReducer(next, initial)
  const [connected, setConnected] = useState(false)

  useEffect(() => {
    let active = true
    const disconnect = connect({
      onEvent: (event) => active && dispatch(event),
      onFailure: (message) => active && dispatch({ kind: "Failed", data: message })
    }).then((unlisten) => {
      if (active) setConnected(true)
      return unlisten
    })
    return () => {
      active = false
      void disconnect.then((unlisten) => unlisten())
    }
  }, [])

  return { status, connected }
}
